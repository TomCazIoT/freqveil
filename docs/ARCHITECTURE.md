# Architecture

## État actuel

La CLI minimale (`src/main.rs`, `src/cli.rs`) expose l'aide et la version via
`clap`. La bibliothèque (`src/lib.rs`) expose deux modules indépendants de la
CLI :

- `audio::PcmAudio`, qui lit et écrit des fichiers WAV PCM entiers en mémoire ;
- `dsp`, qui fournit une DCT-II/III orthonormée et une transformée par blocs
  avec fenêtrage et recouvrement.

La stéganographie, la cryptographie et l'analyse ne sont pas encore reliées à
la CLI. Aucun payload n'est encore inséré ou extrait.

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

## Cible progressive

Le cahier des charges prévoit des responsabilités distinctes pour la CLI,
le domaine, l'audio, le DSP, la stéganographie, la cryptographie et
l'analyse. Elles seront introduites au besoin, après validation des
interfaces et des tests de chaque étape. La logique métier ne devra pas
dépendre de `clap` ni du format de sortie terminal.
