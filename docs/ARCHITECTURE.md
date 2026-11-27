# Architecture

## État actuel

La CLI minimale (`src/main.rs`, `src/cli.rs`) expose l'aide et la version via
`clap`. La bibliothèque (`src/lib.rs`) expose `audio::PcmAudio`, qui lit et
écrit des fichiers WAV PCM entiers en mémoire. DSP, stéganographie,
cryptographie et analyse ne sont pas encore implémentés.

La représentation audio garde les métadonnées prises en charge (canaux,
fréquence et profondeur) et les échantillons entiers en `i32`, sans mise à
l'échelle. La lecture borne l'allocation à 512 Mio de données échantillons.

## Cible progressive

Le cahier des charges prévoit des responsabilités distinctes pour la CLI,
le domaine, l'audio, le DSP, la stéganographie, la cryptographie et
l'analyse. Elles seront introduites au besoin, après validation des
interfaces et des tests de chaque étape. La logique métier ne devra pas
dépendre de `clap` ni du format de sortie terminal.