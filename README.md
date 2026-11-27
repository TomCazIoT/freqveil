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
existantes ne sont pas écrasées sans `--force`. L'écriture passe par un
fichier temporaire mis en place seulement en cas de succès : un échec ne détruit
jamais un fichier existant. Une sortie identique à l'entrée est refusée. Avant
d'écrire, `encode` vérifie que le payload se ré-extrait des échantillons PCM. Un
signal trop proche de la pleine échelle (écrêtage) est refusé, avec la réduction
de niveau à appliquer. `decode` signale l'absence de payload avant de demander
le mot de passe et crée le fichier extrait en mode `0600` sous Unix. Les diagnostics vont sur
stderr ; les données extraites sont écrites dans le fichier indiqué par
`--output`.

L'API Rust `freqveil::audio::PcmAudio` lit et écrit les WAV PCM entiers
mono/stéréo de 8, 16, 24 ou 32 bits. Les échantillons sont conservés sans
conversion numérique. Les WAV IEEE float et les autres nombres de canaux
sont refusés. Les échantillons lus sont limités à 512 Mio en `i32`. `encode` ne
transforme que les blocs qui portent le payload et garde une copie `i32` du
signal : le pic mémoire est d'environ deux fois la taille des échantillons.
`decode` n'analyse que les blocs de l'en-tête et du payload. La lecture WAV
reste entièrement en mémoire, sans streaming. L'écriture refuse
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

L'API Rust `freqveil::pipeline` assemble la chaîne complète utilisée par la CLI.
Elle écrit le format embarqué **v2** : canaux traités séparément, pas de
quantification relatif à la pleine échelle (16 en 16 bits, 4096 en 24 bits) et
paramètres enregistrés dans l'en-tête. Elle relit aussi les fichiers v1. Un
fichier v2 en 24 bits reste décodable après conversion en 16 bits.

L'API Rust `freqveil::steganography` fournit le format du payload de test
versionné (`FVTP`), la conversion octets/bits MSB-first, le calcul de capacité
et l'insertion/extraction QIM dans les coefficients DCT ou FFT, avec le pas
`Q = 16`. Le format inclut un CRC-32 de détection de corruption, pas une
authentification cryptographique. L'extraction suppose le même alignement et la
même configuration que l'insertion. Voir `docs/FORMAT.md` et
`docs/ALGORITHMS.md`.

L'API Rust `freqveil::mp3` encode et décode le MP3 via `rusty_mp3` pour les
études de robustesse. Voir `docs/ALGORITHMS.md`.

Pour mesurer les performances du pipeline (signal stéréo de 5 minutes en
mémoire) :

```sh
cargo run --release --example pipeline_bench
```

Pour mesurer la robustesse synthétique :

```sh
cargo run --release --example robustness
```

L'API Rust `freqveil::crypto` fournit un conteneur chiffré Argon2id/AES-256-GCM
avec sel et nonce aléatoires, paramètres bornés et authentification de
l'en-tête. Les vecteurs connus Argon2id et AES-256-GCM sont vérifiés par les
tests. Voir `docs/SECURITY.md` et `docs/FORMAT.md`. Les commandes `encode` et
`decode` insèrent ce conteneur dans le signal (structure décrite dans
`docs/FORMAT.md`).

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
- La présence d'un payload est détectable par qui connaît l'algorithme
  (signature en clair). Voir `docs/SECURITY.md`.
- Un audit complet et le plan de remédiation sont dans `docs/AUDIT.md`.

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
