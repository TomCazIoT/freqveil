# freqveil

`freqveil` est un outil expérimental en ligne de commande consacré à la
stéganographie audio. Le dépôt contient une CLI minimale (`--help`,
`--version`), une bibliothèque de lecture/écriture WAV PCM entier et un
laboratoire DSP à base de DCT par blocs. Aucun algorithme stéganographique ou
chiffrement n'est encore implémenté.

## Prérequis

- Rust stable, avec Cargo, rustfmt et Clippy

## Utilisation actuelle

```sh
cargo run -- --help
cargo run -- --version
```

L'API Rust `freqveil::audio::PcmAudio` lit et écrit les WAV PCM entiers
mono/stéréo de 8, 16, 24 ou 32 bits. Les échantillons sont conservés sans
conversion numérique. Les WAV IEEE float et les autres nombres de canaux
sont refusés. Les buffers en mémoire sont limités à 512 Mio; le traitement
audio par blocs en streaming n'est pas encore disponible. L'écriture refuse
d'écraser un fichier existant.

L'API Rust `freqveil::dsp` fournit une DCT-II/III orthonormée et une
transformée par blocs avec fenêtre rectangulaire ou sinus à 50 % de
recouvrement. La synthèse conserve la longueur d'entrée et l'énergie à
l'erreur flottante près. Les conventions mathématiques, les paramètres et les
erreurs mesurées sont documentés dans `docs/ALGORITHMS.md`. Pour reproduire la
mesure d'erreur :

```sh
cargo run --release --example dsp_error
```

## Contrôles qualité

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo build --release
```

Ces contrôles sont également exécutés par GitHub Actions lors des push et
pull requests.

## Feuille de route

La prochaine étape prévue est un payload de test inséré dans les coefficients
DCT, sans chiffrement. La cryptographie AES-256-GCM/Argon2id, les commandes
`encode`/`decode` et l'analyse de capacité viendront ensuite. Ces éléments sont
des travaux futurs, pas des capacités disponibles dans cette version.

Les limites de sécurité, de format et d'algorithmes seront documentées au
fur et à mesure de leur implémentation. La stéganographie ne garantit ni
l'invisibilité ni la résistance à toutes les analyses ou transformations.
