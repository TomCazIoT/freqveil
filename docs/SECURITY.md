# Sécurité

## État actuel

Le module `freqveil::crypto` implémente un conteneur chiffré :

- dérivation de clé : Argon2id ;
- chiffrement authentifié : AES-256-GCM ;
- sel de 16 octets et nonce de 12 octets générés avec `getrandom` ;
- paramètres Argon2id stockés dans l'en-tête et authentifiés comme données
  associées ;
- tag d'authentification AES-GCM de 128 bits.

Le payload de test `freqveil::steganography` reste non chiffré. Aucune
commande CLI n'accepte encore de mot de passe et aucune donnée n'est insérée
dans un signal audio. Le conteneur est une brique cryptographique testée, pas
encore un outil de protection de contenu.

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

## Limites

- Le conteneur n'est pas encore relié au payload de test ni à la
  stéganographie.
- Aucun mot de passe n'est demandé à l'utilisateur et aucun fichier n'est
  protégé.
- La stéganographie ne rend pas la présence des données invisible ; le
  chiffrement ne rend pas l'analyse stéganographique inutile.
- Aucune garantie de sécurité absolue n'est fournie.
- `cargo audit` et `cargo deny` n'ont pas été lancés.
