# Format embarqué

## État actuel

Le module `freqveil::steganography` définit le cadre `FVTP`, la conversion
octets/bits, le calcul de capacité et l'insertion/extraction QIM. Le module
`freqveil::crypto` définit le conteneur chiffré `FVCR`.

## Données réellement insérées par `encode`

La commande `encode` imbrique trois couches :

```text
FVTP (algorithme 0, CRC-32, en clair dans le signal)
└── FVCR (Argon2id + AES-256-GCM)
    └── FVTP (algorithme 0, CRC-32, chiffré)
        └── données utilisateur
```

Surcharge totale : `16 + 72 + 16 = 104` octets, soit 832 bits. Le cadre `FVTP`
extérieur permet au décodeur de reconnaître la présence d'un payload et de
connaître sa longueur avant tout calcul Argon2. Le `FVTP` intérieur est
redondant avec l'authentification GCM : il pourra être supprimé dans une
version 2 du format.

Conséquence : la signature `FVTP` et l'en-tête `FVCR` (paramètres Argon2, sel,
nonce) sont lisibles par quiconque connaît l'algorithme. La présence d'un
payload n'est donc pas dissimulée à un analyste qui connaît `freqveil` (voir
`docs/SECURITY.md`).

## Payload de test, version 1

Tous les champs multi-octets sont en little-endian.

| Offset | Taille | Champ | Valeur |
| ---: | ---: | --- | --- |
| 0 | 4 | Signature | `FVTP` |
| 4 | 1 | Version du format | `1` |
| 5 | 1 | Algorithme | `0` = DCT par blocs |
| 6 | 2 | Drapeaux réservés | `0` |
| 8 | 4 | Longueur des données | `u32`, en octets |
| 12 | `N` | Données | octets bruts |
| `12 + N` | 4 | CRC-32 | IEEE, little-endian |

Taille fixe de surcharge : `HEADER_LEN + CHECKSUM_LEN = 12 + 4 = 16` octets.

Le CRC-32 couvre l'en-tête et les données, c'est-à-dire les octets
`0..12 + N`. Il ne couvre pas lui-même.

### Validation au décodage

Le décodeur vérifie, dans cet ordre :

1. longueur totale au moins 16 octets ;
2. signature `FVTP` ;
3. version connue (`1`) ;
4. identifiant d'algorithme connu (`0`) ;
5. drapeaux réservés à zéro ;
6. longueur déclarée cohérente avec la longueur réelle, sans octets manquants
   ni octets en trop ;
7. CRC-32 identique.

Un payload absent, tronqué, de version inconnue, avec des drapeaux non nuls,
avec des octets en trop ou dont le CRC diffère est refusé. Le décodeur ne
retourne jamais de données partiellement validées.

### Limites du format

- La longueur est limitée à `u32::MAX` octets par le champ de longueur. La
  capacité réelle dépend du signal et reste bien inférieure.
- Le CRC-32 détecte les altérations accidentelles. Ce n'est pas une
  authentification cryptographique : un attaquant peut recalculer le CRC après
  modification. AES-256-GCM apportera l'authentification à l'étape suivante.
- Aucune compression, aucun chiffrement et aucun nom de fichier ne sont
  stockés.
- Une version ou un algorithme inconnu est refusé ; aucune compatibilité
  implicite n'est supposée.
- Toute modification incompatible du format devra incrémenter la version.

## Bits

Les octets sont convertis en bits du bit de poids fort vers le bit de poids
faible. Pour l'octet `0b1010_0001`, l'ordre est
`1, 0, 1, 0, 0, 0, 0, 1`. La conversion inverse exige une longueur multiple de
8 et des valeurs strictement égales à 0 ou 1.

## Capacité

Le modèle actuel suppose un bit par coefficient utilisable. Il ne choisit pas
les coefficients : l'appelant fournit leur nombre. La capacité est calculée
ainsi :

```text
bits bruts        = nombre de coefficients utilisables
surcharge         = 16 octets * 8 = 128 bits
bits nets         = max(0, bits bruts - surcharge)
octets de payload = bits nets / 8
```

`PayloadCapacity::can_hold(n)` vérifie que
`(n + 16) * 8 <= bits bruts`. La capacité est donc exprimée en bits bruts, en
bits nets après surcharge et en octets entiers de données utilisateur.

Seuls les blocs **complets** comptent : un dernier bloc partiel ne peut pas
transporter de bits (voir `docs/ALGORITHMS.md`). La commande `analyze` soustrait
ensuite la surcharge totale de 104 octets décrite plus haut.

Cette estimation n'inclut pas encore :

- un préambule ou une synchronisation supplémentaire au-delà de la signature ;
- la redondance ou les codes correcteurs ;
- les paramètres exacts de l'algorithme d'insertion au-delà du pas `Q = 16`.

La sélection des coefficients est désormais définie : tous les coefficients AC
(`1..N`) de chaque bloc rectangulaire **complet** de 64 échantillons, à raison
d'un bit par coefficient. Le coefficient DC est exclu.

La capacité annoncée par `analyze` est vérifiée par un test d'intégration :
encodage puis décodage à la limite exacte, sur une longueur qui n'est pas un
multiple de 64. Un signal proche de la pleine échelle peut toutefois faire
échouer l'encodage (écrêtage).

## Synchronisation

L'insertion commence au premier échantillon et utilise la configuration de
blocs rectangulaires de 64 échantillons. La signature `FVTP` est le premier
champ du payload encodé. Aucun balayage de synchronisation n'est implémenté :
le décodeur doit utiliser la même configuration et le même alignement que
l'encodeur. Le décodeur valide la signature, la version, l'algorithme et les
drapeaux **avant** d'utiliser la longueur déclarée. Un signal sans payload est
donc signalé comme tel (« no freqveil payload found ») au lieu d'une erreur de
longueur. Une configuration différente produit une erreur de format ou de CRC.

## Conteneur chiffré

Le module `freqveil::crypto` définit un conteneur chiffré indépendant du
payload de test. Tous les champs multi-octets sont en little-endian.

| Offset | Taille | Champ | Valeur |
| ---: | ---: | --- | --- |
| 0 | 4 | Signature | `FVCR` |
| 4 | 1 | Version | `1` |
| 5 | 1 | KDF | `0` = Argon2id |
| 6 | 1 | Chiffrement | `0` = AES-256-GCM |
| 7 | 1 | Réservé | `0` |
| 8 | 4 | `m_cost` Argon2id | KiB |
| 12 | 4 | `t_cost` Argon2id | itérations |
| 16 | 4 | `p_cost` Argon2id | parallélisme |
| 20 | 16 | Sel | aléatoire |
| 36 | 12 | Nonce | aléatoire |
| 48 | 8 | Longueur du ciphertext | `u64`, octets |
| 56 | `N` | Ciphertext + tag | AES-GCM, tag de 16 octets |

Taille fixe de surcharge : `HEADER_LEN + TAG_LEN = 56 + 16 = 72` octets.

Les 56 octets d'en-tête sont utilisés comme données associées (AAD) pour
AES-GCM, y compris la longueur du ciphertext. Un en-tête ou un ciphertext
altéré provoque un échec de déchiffrement.

Validation :

- longueur totale au moins 72 octets ;
- signature `FVCR` ;
- version, KDF et chiffrement connus ;
- champ réservé à zéro ;
- paramètres Argon2id dans les bornes et valides selon Argon2 ;
- longueur déclarée égale à la longueur réelle du ciphertext ;
- authentification AES-GCM.

Un mauvais mot de passe et une altération produisent la même erreur générique,
sans distinguer la cause.

## Compatibilité

Seule la version 1 est prise en charge. Les versions inconnues sont rejetées
explicitement.
