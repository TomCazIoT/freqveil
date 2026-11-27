# Journal des modifications

Les changements notables du projet sont consignés ici.

## [Non publié]

Corrections issues de l'audit (`docs/AUDIT.md`, lot A). Le format embarqué est
inchangé : les fichiers produits auparavant restent décodables.

- Correction : la capacité ne compte plus le dernier bloc partiel, qui ne
  pouvait pas transporter de bits. `analyze` annonçait jusqu'à 7 octets de trop,
  et un encodage à la limite produisait un fichier indécodable.
- Correction : un échec d'`encode` ou de `decode` avec `--force` ne supprime plus
  la sortie existante. L'écriture passe par un fichier temporaire mis en place
  après succès. `--output` identique à `--input` est refusé.
- `encode` vérifie l'extraction depuis les échantillons PCM entiers avant
  d'écrire. Un signal écrêté produit un message explicite avec la réduction de
  niveau à appliquer.
- `encode` contrôle la capacité avant de lire le fichier, de demander le mot de
  passe et d'exécuter Argon2.
- `decode` détecte l'absence de payload (signature validée avant la longueur)
  avant de demander le mot de passe, et crée le fichier extrait en mode `0600`
  sous Unix.
- QIM : le coefficient est déplacé vers le voisin de bonne parité le plus
  proche. La distorsion maximale passe de 1,5 Q à Q, sans biais. Le
  changement est compatible avec le décodeur.
- Message de déchiffrement clarifié : « wrong password or corrupted data ».
- `PcmAudio::from_f64_samples_saturating` ajouté ; la documentation de
  `from_f64_samples` correspond désormais à son comportement (erreur hors
  plage), et la spec est validée avant le calcul de plage.
- Le mot de passe lu sur l'entrée standard est limité à 4096 octets.
- Documentation corrigée : README, FORMAT (imbrication réelle des couches),
  SECURITY (présence détectable), ARCHITECTURE, ALGORITHMS (mesures refaites).

## [1.0.0] - Version stabilisée

- CLI avec `encode`, `decode`, `analyze` et `compare`.
- Lecture et écriture de WAV PCM entier mono/stéréo en 8, 16, 24 et 32 bits.
- DCT orthonormée et transformée par blocs avec fenêtre rectangulaire ou
  sinus.
- Transformée de Fourier par blocs expérimentale.
- Payload de test versionné `FVTP` avec CRC-32.
- Insertion et extraction QIM dans les coefficients DCT ou FFT.
- Conteneur chiffré Argon2id/AES-256-GCM avec paramètres bornés.
- Analyse de capacité brute, nette et en octets/KiB.
- Comparaison de signaux avec MSE, SNR, différence de niveau et erreur
  maximale.
- Suite de robustesse synthétique et étude MP3 via `rusty_mp3`.
- Documentation de l'architecture, des algorithmes, du format et de la
  sécurité.

## [0.1.0] - Initialisation

- Création du socle Cargo pour `freqveil`.
- Ajout de l'aide et de l'option de version.
- Ajout des tests CLI et des contrôles CI.
- Aucun traitement audio ou stéganographique n'est encore fourni.
