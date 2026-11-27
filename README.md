# freqveil

`freqveil` est un outil expérimental en ligne de commande consacré à la
stéganographie audio. Le dépôt contient une CLI avec les commandes `encode`
et `decode`, une bibliothèque de lecture/écriture WAV PCM entier, un
laboratoire DSP à base de DCT par blocs et un conteneur chiffré
Argon2id/AES-256-GCM. Le payload de test est inséré dans les coefficients DCT
et chiffré avant insertion.

## Prérequis

- Rust stable, avec Cargo, rustfmt et Clippy

## Utilisation actuelle

```sh
cargo run -- --help
cargo run -- --version
```

Encodage :

```sh
cargo run -- encode \
  --input musique.wav \
  --output secret.wav \
  --message "Rendez-vous à 22h" \
  --password-prompt
```

Pour un fichier :

```sh
cargo run -- encode \
  --input musique.wav \
  --output secret.wav \
  --file document.pdf \
  --password-prompt
```

Décodage :

```sh
cargo run -- decode \
  --input secret.wav \
  --output extrait.bin \
  --password-prompt
```

Analyse de capacité :

```sh
cargo run -- analyze --input musique.wav
```

Comparaison de deux fichiers :

```sh
cargo run -- compare \
  --original musique.wav \
  --modified secret.wav
```

Le mot de passe est saisi masqué ou lu depuis l'entrée standard avec
`--password-stdin`. Il n'est jamais passé en argument de commande. Les sorties
existentes ne sont pas écrasées sans `--force`. Les diagnostics vont sur
stderr ; les données extraites sont écrites dans le fichier indiqué par
`--output`.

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

L'API Rust `freqveil::steganography` fournit le format du payload de test
versionné (`FVTP`), la conversion octets/bits MSB-first, le calcul de capacité
et l'insertion/extraction QIM dans les coefficients DCT ou FFT, avec le pas
`Q = 16`. Le format inclut un CRC-32 de détection de corruption, pas une
authentification cryptographique. L'extraction suppose le même alignement et la
même configuration que l'insertion. Voir `docs/FORMAT.md` et
`docs/ALGORITHMS.md`.

L'API Rust `freqveil::mp3` encode et décode le MP3 via `rusty_mp3` pour les
études de robustesse. Voir `docs/ALGORITHMS.md`.

Pour mesurer la robustesse synthétique :

```sh
cargo run --release --example robustness
```

L'API Rust `freqveil::crypto` fournit un conteneur chiffré Argon2id/AES-256-GCM
avec sel et nonce aléatoires, paramètres bornés et authentification de
l'en-tête. Les vecteurs connus Argon2id et AES-256-GCM sont vérifiés par les
tests. Voir `docs/SECURITY.md` et `docs/FORMAT.md`. Le conteneur n'est pas
encore relié au payload ni à la stéganographie.

## Installation

```sh
cargo build --release
./target/release/freqveil --version
```

Ou installation locale :

```sh
cargo install --path .
freqveil --version
```

## Limites connues

- Aucun profil mesuré n'est défini.
- La QIM à pas fixe n'est pas robuste à l'échelle, au rééchantillonnage ni
  au recadrage.
- La compression MP3 n'est pas supportée par `encode`/`decode`.
- Les métriques de qualité mesurent l'erreur d'échantillon, pas la perception.
- Aucun traitement audio par blocs en streaming.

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

Le projet est stabilisé en version 1.0.0. Les travaux futurs incluent les
profils mesurés, la robustesse à la compression avec pertes et les algorithmes
alternatifs. La stéganographie ne garantit ni l'invisibilité ni la résistance
à toutes les analyses ou transformations.
