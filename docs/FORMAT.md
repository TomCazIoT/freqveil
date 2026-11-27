# Format embarqué

## Vue d'ensemble

`freqveil encode` écrit le **format version 2**. `freqveil decode` lit les
versions 2 et 1. Le code de référence est `freqveil::pipeline`
(`src/pipeline.rs`) ; le cadre v2 est défini dans
`src/steganography/frame.rs`.

```text
Format v2 (encode actuel)            Format v1 (lecture seule)
FVTP v2 (paramètres, CRC-32)         FVTP v1 (CRC-32)
└── FVCR (Argon2id + AES-256-GCM)    └── FVCR
    └── données utilisateur              └── FVTP v1 (CRC-32)
                                             └── données utilisateur
surcharge : 20 + 72 = 92 octets      surcharge : 16 + 72 + 16 = 104 octets
```

Le cadre extérieur est en clair dans le signal. Il permet de reconnaître un
payload et d'en connaître la longueur avant toute dérivation Argon2. La
présence d'un payload n'est donc pas dissimulée à un analyste qui connaît
`freqveil` (voir `docs/SECURITY.md`).

## Cadre version 2

Tous les champs multi-octets sont en little-endian.

| Offset | Taille | Champ | Valeur |
| ---: | ---: | --- | --- |
| 0 | 4 | Signature | `FVTP` |
| 4 | 1 | Version | `2` |
| 5 | 1 | Transformée porteuse | `0` = DCT par blocs, `1` = FFT par blocs |
| 6 | 2 | Réservé | `0` |
| 8 | 1 | `log2` de la taille de bloc | `6` (blocs de 64) |
| 9 | 1 | Pas relatif `r` | `Q = 2^(bits-1-r)` ; `11` (8 bits : `3`) |
| 10 | 1 | Disposition des canaux | `0` = blocs entrelacés par canal |
| 11 | 1 | Réservé | `0` |
| 12 | 4 | Longueur des données | `u32`, octets |
| 16 | `N` | Données | conteneur `FVCR` |
| `16 + N` | 4 | CRC-32 | IEEE, sur les octets `0..16 + N` |

Surcharge du cadre : 20 octets.

### Disposition dans le signal (v2)

1. Les canaux sont séparés (désentrelacés). Chaque canal est découpé en blocs
   rectangulaires **complets** de 64 échantillons ; un dernier bloc partiel
   n'est jamais utilisé.
2. Le flux de bits (octets MSB-first) est découpé en tranches de 63 bits, une
   par bloc. La tranche `i` va au canal `i mod C`, dans le bloc `i div C`.
   Ordre en stéréo : bloc 0 L, bloc 0 R, bloc 1 L, bloc 1 R, ...
3. Dans chaque bloc, les bits occupent les coefficients AC `1..63` de la DCT
   orthonormée, par QIM avec le pas `Q` (voir `docs/ALGORITHMS.md`).

Le pas dépend de la profondeur : `Q = max(16, 2^(bits-1-11))`, soit 16 en 8 et
16 bits, 4096 en 24 bits et 2^20 en 32 bits. Le décodeur calcule `Q` à partir
de la profondeur du fichier qu'il lit. Il vérifie ensuite que les paramètres
de l'en-tête (transformée, taille de bloc, `r`, disposition) correspondent
à ceux qu'il utilise. Sinon, il renvoie une erreur explicite, au lieu de
produire des données fausses.

### Validation au décodage (v2)

Dans l'ordre : signature, version, transformée connue, champs réservés nuls,
disposition connue, taille de bloc et pas dans les bornes, paramètres
identiques à ceux du décodeur, longueur cohérente avec les bits disponibles,
puis CRC-32. Le conteneur `FVCR` est ensuite authentifié par AES-GCM.

## Détection de version

`pipeline::extract_embedded` lit d'abord les 16 premiers octets selon la
disposition v2. Si la signature et la version 2 sont présentes, le cadre v2 est
décodé. Sinon, il relit le signal selon la disposition v1 : échantillons
entrelacés, `Q = 16`. Si aucune des deux ne trouve la signature, l'erreur est
« no freqveil payload found ». Pour un fichier mono en 8 ou 16 bits, les deux
dispositions coïncident et l'octet de version tranche.

## Payload de test `FVTP` version 1 (API et format v1)

Tous les champs multi-octets sont en little-endian.

| Offset | Taille | Champ | Valeur |
| ---: | ---: | --- | --- |
| 0 | 4 | Signature | `FVTP` |
| 4 | 1 | Version du format | `1` |
| 5 | 1 | Algorithme | `0` = DCT par blocs, `1` = FFT par blocs |
| 6 | 2 | Drapeaux réservés | `0` |
| 8 | 4 | Longueur des données | `u32`, en octets |
| 12 | `N` | Données | octets bruts |
| `12 + N` | 4 | CRC-32 | IEEE, little-endian |

Taille fixe de surcharge : `HEADER_LEN + CHECKSUM_LEN = 12 + 4 = 16` octets.

Le CRC-32 couvre l'en-tête et les données, c'est-à-dire les octets
`0..12 + N`. Il ne couvre pas lui-même.

### Validation au décodage (v1)

Le décodeur vérifie, dans cet ordre :

1. longueur totale au moins 16 octets ;
2. signature `FVTP` ;
3. version connue (`1`) ;
4. identifiant d'algorithme connu (`0` ou `1`) ;
5. drapeaux réservés à zéro ;
6. longueur déclarée cohérente avec la longueur réelle, sans octets manquants
   ni octets en trop ;
7. CRC-32 identique.

Un payload absent, tronqué, de version inconnue, avec des drapeaux non nuls,
avec des octets en trop ou dont le CRC diffère est refusé. Le décodeur ne
retourne jamais de données partiellement validées.

### Limites du format v1

- La longueur est limitée à `u32::MAX` octets par le champ de longueur. La
  capacité réelle dépend du signal et reste bien inférieure.
- Le CRC-32 détecte les altérations accidentelles. Ce n'est pas une
  authentification cryptographique : un attaquant peut recalculer le CRC après
  modification. Dans `encode`, l'authentification est apportée par le
  conteneur AES-256-GCM.
- Aucune compression, aucun chiffrement propre et aucun nom de fichier ne sont
  stockés. Les paramètres de la porteuse (taille de bloc, pas, disposition des
  canaux) ne sont pas enregistrés : c'est la raison principale de la version 2.
- Une version ou un algorithme inconnu est refusé ; aucune compatibilité
  implicite n'est supposée.
- Toute modification incompatible du format devra incrémenter la version.

### Disposition dans le signal (v1)

Les échantillons **entrelacés** (L, R, L, R...) sont traités comme un seul
signal, en blocs complets de 64 échantillons, avec `Q = 16` quelle que soit la
profondeur. Les bits remplissent les coefficients AC bloc après bloc. Le
conteneur `FVCR` contient lui-même un second payload `FVTP` v1 qui entoure les
données utilisateur.

## Bits

Les octets sont convertis en bits du bit de poids fort vers le bit de poids
faible. Pour l'octet `0b1010_0001`, l'ordre est
`1, 0, 1, 0, 0, 0, 0, 1`. La conversion inverse exige une longueur multiple de
8 et des valeurs strictement égales à 0 ou 1.

## Capacité (v2)

```text
blocs par canal   = floor(trames / 64)
bits bruts        = canaux * blocs par canal * 63
octets bruts      = floor(bits bruts / 8)
données nettes    = max(0, octets bruts - 92)
```

`freqveil analyze` affiche ces valeurs. Un test d'intégration vérifie la
valeur annoncée par un encodage suivi d'un décodage à la limite exacte, sur une
longueur qui n'est pas un multiple de 64. L'estimation suppose un canal PCM
sans pertes. Un signal proche de la pleine échelle peut faire échouer
l'encodage (écrêtage détecté par la vérification).

Non inclus : redondance, codes correcteurs, synchronisation par balayage.

## Synchronisation

L'insertion commence au premier échantillon de chaque canal. Aucun balayage
n'est implémenté : un recadrage du début du fichier rend le payload
illisible. La signature est validée avant la longueur : un signal sans payload
est signalé comme tel.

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

- Version 2 : écrite et lue.
- Version 1 : lue uniquement (fichiers produits jusqu'au commit `993944c`).
- Toute autre version est refusée explicitement.
- Les fichiers de référence `tests/fixtures/v1_*.wav` et `v2_*.wav` sont
  décodés par `tests/format_compat.rs` ; ils ne doivent pas être régénérés.
- L'API `steganography::embed`/`extract` (payload `FVTP` v1 sur un signal
  unique) reste disponible pour les expériences et le module de robustesse.
