# Format embarqué

## État actuel

Le module `freqveil::steganography` définit et implémente le format du payload
de test non chiffré, la conversion octets/bits et le calcul de capacité. Aucune
insertion dans les coefficients DCT et aucune extraction depuis un signal audio
ne sont encore implémentées. Le format décrit ici est un jalon expérimental,
pas le format sécurisé final.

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

Cette estimation n'inclut pas encore :

- un préambule ou une synchronisation supplémentaire au-delà de la signature ;
- la redondance ou les codes correcteurs ;
- les paramètres exacts de l'algorithme d'insertion au-delà du pas `Q = 16`.

La sélection des coefficients est désormais définie : tous les coefficients AC
(`1..N`) de chaque bloc rectangulaire de 64 échantillons, à raison d'un bit
par coefficient. Le coefficient DC est exclu.

Cette estimation reste théorique : elle ne doit pas être présentée comme une
capacité garantie tant que l'insertion réelle et les essais d'encodage ne
l'ont pas vérifiée.

## Synchronisation

L'insertion commence au premier échantillon et utilise la configuration de
blocs rectangulaires de 64 échantillons. La signature `FVTP` est le premier
champ du payload encodé. Aucun balayage de synchronisation n'est implémenté :
le décodeur doit utiliser la même configuration et le même alignement que
l'encodeur. Un signal sans payload ou une configuration différente produit une
erreur de format ou de CRC.

## Compatibilité

Seule la version 1 est prise en charge. Les versions inconnues sont rejetées
explicitement.
