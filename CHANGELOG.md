# Journal des modifications

Les changements notables du projet sont consignés ici.

## [0.1.0] - Initialisation

- Création du socle Cargo pour `freqveil`.
- Ajout de l'aide et de l'option de version.
- Ajout des tests CLI et des contrôles CI.
- Aucun traitement audio ou stéganographique n'est encore fourni.

## [Non publié] - Lecture et écriture WAV PCM

- Ajout de l'API Rust pour lire et écrire du WAV PCM entier mono/stéréo en
	8, 16, 24 et 32 bits.
- Refus des WAV IEEE float, des formats de canaux non pris en charge et de
	l'écrasement d'un fichier existant.
- Ajout d'une limite de 512 Mio pour les données PCM en mémoire.