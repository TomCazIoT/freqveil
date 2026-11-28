# Sécurité

## État actuel

Le module `freqveil::crypto` implémente un conteneur chiffré et les commandes
`encode` et `decode` l'utilisent avec Argon2id/AES-256-GCM. Le mot de passe
est saisi masqué ou lu depuis l'entrée standard ; il n'est jamais passé en
argument de commande. Les sorties existantes ne sont pas écrasées sans
`--force`. Le payload de test est chiffré avant insertion dans le signal audio.

Le module `freqveil::steganography` reste non chiffré en interne : le CRC-32
du payload de test est conservé, mais le secret est protégé par le conteneur.
Aucun nom de fichier n'est stocké dans le payload.

## Dérivation de clé

- Algorithme : Argon2id, version `0x13`.
- Sel : 16 octets aléatoires, propre à chaque chiffrement.
- Sortie : 32 octets, utilisés comme clé AES-256.
- Paramètres par défaut : `m = 19456` KiB, `t = 2`, `p = 1`.
- Bornes acceptées par l'application : `m <= 262144` KiB, `1 <= t <= 10`,
  `1 <= p <= 16`, avec les contraintes d'Argon2 (`m >= 8 * p`).
- Les paramètres sont validés avant toute allocation importante. Un paramètre
  invalide provoque une erreur sans dérivation.

## Chiffrement

- Algorithme : AES-256-GCM.
- Nonce : 12 octets aléatoires, unique pour la clé considérée.
- Données associées : l'en-tête complet du conteneur, y compris la longueur
  du ciphertext.
- Tag : 128 bits, produit et vérifié par AES-GCM.

La réutilisation d'un nonce avec la même clé est évitée par la génération
aléatoire du sel et du nonce à chaque chiffrement. La probabilité de collision
est négligeable pour les volumes visés ; aucune contre-mesure supplémentaire
n'est implémentée.

## Format du conteneur

Le format est documenté dans `docs/FORMAT.md`. Il contient la signature, la
version, les identifiants d'algorithme, les paramètres Argon2id, le sel, le
nonce, la longueur du ciphertext et le ciphertext avec son tag.

Les métadonnées critiques sont authentifiées comme AAD. Un mot de passe
incorrect et un ciphertext ou un en-tête altéré produisent la même erreur
générique, sans révéler la cause.

## Vérification

- Vecteur connu Argon2id (mot de passe `password`, sel `somesalt`,
  `m = 65536`, `t = 2`, `p = 1`) ;
- Vecteur connu AES-256-GCM (vecteur NIST, plaintext vide) ;
- aller-retour avec paramètres par défaut et personnalisés ;
- mauvais mot de passe ;
- altération du ciphertext et de l'en-tête ;
- en-têtes invalides ou tronqués ;
- bornes des paramètres.

Ces tests vérifient l'intégration, pas la résistance à une attaque réelle.

## Fichiers de sortie

- `encode` et `decode` écrivent d'abord dans un fichier temporaire du
  répertoire de destination. Le fichier n'est mis en place qu'après succès
  complet : par lien physique sans `--force`, ce qui n'écrase jamais rien, ou
  par `rename` avec `--force`. Un échec ne détruit donc pas un fichier existant.
- Une sortie identique à l'entrée est refusée, même avec `--force`.
- Le fichier extrait par `decode` est créé avec les droits `0600` sous Unix.
- `encode` vérifie que le payload se ré-extrait des échantillons PCM entiers
  avant d'écrire.

## Format v2

Le format v2 supprime le payload `FVTP` intérieur, redondant avec
l'authentification GCM. Le cadre extérieur v2 enregistre les paramètres de la
porteuse ; il n'est pas authentifié par AES-GCM, mais il est protégé par un
CRC-32, et le décodeur refuse des paramètres différents des siens. Une
altération de ces champs empêche au pire le décodage. Elle ne peut pas faire
accepter des données non authentifiées, puisque le conteneur `FVCR` reste
vérifié par AES-GCM.

## Limites

- **Présence détectable.** La signature `FVTP`, la longueur et l'en-tête `FVCR`
  (signature, paramètres Argon2id, sel, nonce) sont insérés en clair dans
  l'ordre des coefficients. Toute personne qui connaît l'algorithme peut
  confirmer la présence d'un payload. Le contenu reste confidentiel, mais sa
  présence ne l'est pas.
- **Effacement mémoire partiel.** Le mot de passe, la clé dérivée et les
  données lues ou extraites par la CLI sont tenus dans des tampons `Zeroizing`
  (crate `zeroize`), effacés à leur libération. `aes-gcm` et `argon2` sont
  compilés avec leur feature `zeroize`, qui efface l'état interne AES et les
  blocs Argon2. Restent non effacés : les copies intermédiaires faites par
  `rpassword`, `clap` (texte de `--message`) et l'allocateur lors d'un
  agrandissement de tampon, le texte clair déchiffré à l'intérieur de
  `pipeline` avant son retour, les pages éventuellement écrites en swap ou dans
  un core dump. L'effacement réduit la fenêtre d'exposition ; il ne la supprime
  pas.
- À l'encodage, `--password-prompt` demande une confirmation : une faute de
  frappe rendrait les données irrécupérables. `--password-stdin` n'en demande
  pas (usage scripté).
- Le texte passé par `--message` est visible dans la liste des processus et
  l'historique du shell. Pour un contenu sensible, préférer `--message-stdin`
  ou `--file`.
- La stéganographie ne rend pas la présence des données invisible ; le
  chiffrement ne rend pas l'analyse stéganographique inutile.
- Aucune garantie de sécurité absolue n'est fournie.
- `cargo audit` est exécuté par la CI (base RustSec). `cargo deny` (licences,
  sources) n'est pas encore configuré.
- Le code `unsafe` est interdit dans le crate (`unsafe_code = "forbid"`) ; les
  dépendances en contiennent.
- Le décodeur MP3 `rusty_mp3`, peu répandu, n'est compilé qu'avec la feature
  `mp3` et ne sert qu'au laboratoire de robustesse : la CLI ne l'embarque pas.
