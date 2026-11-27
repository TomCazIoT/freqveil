# Journal des modifications

Les changements notables du projet sont consignés ici.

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
