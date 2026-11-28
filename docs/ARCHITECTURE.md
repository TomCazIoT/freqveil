# Architecture

## État actuel

La CLI (`src/main.rs`, `src/cli.rs`) expose l'aide, la version et les
commandes `encode`, `decode`, `analyze` et `compare` via `clap`. La bibliothèque (`src/lib.rs`)
expose huit modules indépendants de la CLI :

- `audio::PcmAudio`, qui lit et écrit des fichiers WAV PCM entiers en mémoire ;
- `dsp`, qui fournit une DCT-II/III orthonormée, une transformée par blocs
  avec fenêtrage et recouvrement et une transformée de Fourier par blocs ;
- `steganography`, qui définit le payload de test non chiffré, la conversion
  octets/bits, le calcul de capacité et l'insertion/extraction QIM ;
- `crypto`, qui fournit un conteneur chiffré Argon2id/AES-256-GCM ;
- `mp3`, qui encode et décode le MP3 via `rusty_mp3`, compilé seulement avec
  la feature Cargo `mp3` (désactivée par défaut) ;
- `robustness`, qui applique des transformations audio et mesure le taux
  d'erreur binaire pour une méthode donnée (transformation MP3 avec la
  feature `mp3`) ;
- `analysis`, qui compare deux signaux PCM ;
- `pipeline`, qui assemble chiffrement, cadre v2, répartition par canal,
  insertion QIM et vérification. `encode`, `decode` et `analyze` l'utilisent,
  de sorte que la capacité annoncée et l'encodeur partagent le même calcul.
  Il ne transforme que les blocs utiles : préfixe de chaque canal pour
  l'insertion, en-tête puis cadre pour l'extraction.

La comparaison de qualité est exposée par `compare`. La robustesse reste
accessible par l'exemple `robustness`. Aucun profil n'est défini.

Le binaire contient aussi `src/output.rs`, qui gère l'écriture sûre des
sorties : fichier temporaire, mise en place atomique, refus de `input == output`
et droits `0600` pour les données extraites. `src/cli.rs` ne contient plus que
l'analyse des arguments, la saisie du mot de passe (avec confirmation à
l'encodage), la lecture bornée de l'entrée standard et la présentation des
résultats. Les secrets y sont tenus dans des tampons `zeroize::Zeroizing`.

Chaque module définit ses erreurs avec `thiserror` (`AudioError`,
`CryptoError`, `PipelineError`, `AnalysisError`, `Mp3CodecError`,
`TransformError`...). Le code `unsafe` est interdit dans tout le crate.

## Audio

La représentation audio garde les métadonnées prises en charge (canaux,
fréquence et profondeur) et les échantillons entiers en `i32`, sans mise à
l'échelle. La lecture borne l'allocation à 512 Mio de données échantillons.
L'écriture refuse d'écraser un fichier existant et supprime un fichier partiel
si l'écriture échoue.

## DSP

Le module `dsp` est divisé en deux responsabilités :

- `dsp::dct` : DCT-II et DCT-III orthonormées d'une taille fixe, via `rustdct`
  0.7.1 ;
- `dsp::block` : découpage en blocs, fenêtres rectangulaire ou sinus,
  recouvrement-addition et normalisation de reconstruction.

Il travaille uniquement sur des tranches `f64` en mémoire. Il ne dépend ni de
`clap`, ni des fichiers audio, ni du décodage WAV. Les conventions
mathématiques et les paramètres sont documentés dans `docs/ALGORITHMS.md`.

`BlockDctConfig` regroupe la taille de bloc, le saut et la fenêtre. Ses champs
sont privés et ses constructeurs valident les invariants : taille au moins 2,
saut entre 1 et la taille de bloc, taille paire pour le recouvrement sinus à
50 %. `DctSpectrum` conserve la taille de bloc, le saut, la fenêtre et le nombre
d'échantillons d'origine, ce qui permet à la synthèse de vérifier la cohérence
et de restituer exactement la longueur d'entrée.

## Stéganographie

Le module `steganography` prépare et transporte le payload :

- `steganography::payload` : format de test versionné, en-tête, longueur,
  CRC-32, encodage et décodage complets ;
- `steganography::bits` : conversion octets/bits en ordre MSB-first ;
- `steganography::capacity` : capacité brute, surcharge du format et capacité
  nette en octets ;
- `steganography::frame` : cadre `FVTP` version 2 (paramètres de porteuse,
  longueur, CRC-32) ;
- `steganography::embedding` : insertion et extraction QIM dans les
  coefficients AC d'une DCT par blocs rectangulaires de 64 échantillons, avec
  le pas `Q = 16`. L'extraction suppose le même alignement et la même
  configuration.

Le format et les règles de validation sont documentés dans `docs/FORMAT.md`.
Le CRC-32 n'est pas une authentification cryptographique ; voir
`docs/SECURITY.md`.

## Cryptographie

Le module `crypto` fournit un conteneur indépendant :

- `crypto::encrypt` et `crypto::encrypt_with_params` ;
- `crypto::decrypt` ;
- `CryptoParams` avec bornes et validation ;
- dérivation Argon2id et AES-256-GCM avec AAD sur l'en-tête.

Le module ne dépend ni de la CLI ni du DSP. Le conteneur est maintenant utilisé
par les commandes `encode` et `decode`.

## Cible progressive

Le cahier des charges prévoit des responsabilités distinctes pour la CLI,
le domaine, l'audio, le DSP, la stéganographie, la cryptographie et
l'analyse. Elles seront introduites au besoin, après validation des
interfaces et des tests de chaque étape. La logique métier ne devra pas
dépendre de `clap` ni du format de sortie terminal.
