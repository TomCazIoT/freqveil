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

## [Non publié] - Laboratoire DSP

- Ajout du module `freqveil::dsp` avec une DCT-II/III orthonormée via la crate
  `rustdct` 0.7.1.
- Ajout de la transformée par blocs avec fenêtre rectangulaire ou sinus à
  50 % de recouvrement, recouvrement-addition et normalisation aux bords.
- Ajout des tests de reconstruction, de Parseval, des cas connus et des
  erreurs de configuration.
- Ajout de l'exemple `dsp_error` pour mesurer l'erreur numérique de
  reconstruction.

## [Non publié] - Payload de test et capacité

- Ajout du module `freqveil::steganography` avec le format de payload de test
  versionné `FVTP`, en-tête, longueur et CRC-32.
- Ajout de la conversion octets/bits MSB-first et de la conversion inverse.
- Ajout du calcul de capacité brute, de la surcharge du format et de la
  capacité nette en octets.
- Ajout des tests de validation du format, de troncature, de corruption, de
  bits invalides et de capacité.
- Le payload n'est pas encore inséré dans un signal audio ; aucune
  cryptographie n'est fournie.

## [Non publié] - Insertion et extraction DCT

- Ajout de l'insertion QIM du payload de test dans les coefficients AC d'une
  DCT par blocs rectangulaires de 64 échantillons, avec le pas `Q = 16`.
- Ajout de l'extraction correspondante et de la détection de payload absent,
  tronqué ou invalide.
- Ajout des méthodes de conversion `PcmAudio` vers/depuis des échantillons
  `f64`.
- Ajout des tests aller-retour sur signaux `f64`, WAV PCM 16 bits mono et WAV
  PCM 8 bits stéréo.
- Aucun chiffrement ni authentification cryptographique n'est fourni.

## [Non publié] - Commandes `encode` et `decode`

- Ajout des commandes CLI `encode` et `decode`.
- Ajout de la saisie masquée du mot de passe et de la lecture depuis
  l'entrée standard.
- Ajout de la gestion des messages texte, des fichiers binaires, des
  collisions de sortie et de `--force`.
- Ajout des tests d'intégration CLI pour les aller-retours, les mauvais mots
  de passe, la capacité insuffisante et l'écrasement.

## [Non publié] - Analyse de capacité

- Ajout de la commande CLI `analyze`.
- Ajout de l'estimation de capacité brute, de la surcharge du format, du
  conteneur chiffré et de la capacité nette en octets et KiB.
- Ajout des hypothèses explicites et du test de cohérence entre `analyze` et
  `encode`.

## [Non publié] - Analyse de qualité

- Ajout de la commande CLI `compare`.
- Ajout du calcul de MSE, de SNR, de la différence de niveau et de l'erreur
  absolue maximale sur le préfixe commun.
- Ajout des tests unitaires et d'intégration pour les métriques et les formats
  incompatibles.

## [Non publié] - Robustesse et FFT

- Ajout du module `freqveil::robustness` et des transformations audio
  synthétiques.
- Ajout de la mesure du taux d'erreur binaire et du taux de récupération.
- Ajout d'une transformée de Fourier par blocs et d'une insertion QIM
  expérimentale.
- Ajout de l'exemple `robustness` avec les résultats mesurés.
- Aucun profil mesuré n'est encore défini.

## [Non publié] - MP3

- Ajout du module `freqveil::mp3` avec encodage et décodage MP3 via
  `rusty_mp3` 1.2.2.
- Ajout de la compression MP3 à la suite de robustesse synthétique.
- Mesure : le payload n'est pas récupéré avec la QIM à pas fixe actuelle.

## [Non publié] - Conteneur cryptographique

- Ajout du module `freqveil::crypto` avec Argon2id et AES-256-GCM.
- Ajout du format de conteneur `FVCR` avec sel, nonce, paramètres Argon2id,
  longueur et tag, authentifiés comme données associées.
- Ajout de la validation des paramètres et des bornes avant dérivation.
- Ajout des tests de vecteurs connus Argon2id et AES-256-GCM, d'aller-retour,
  de mauvais mot de passe, d'altération et d'en-têtes invalides.
- Le conteneur n'est pas encore relié au payload de test ni à la
  stéganographie.