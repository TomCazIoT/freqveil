# Contribuer

## Environnement

Utiliser Rust stable. Le fichier `rust-toolchain.toml` sélectionne les
composants rustfmt et Clippy. La version minimale prise en charge est Rust 1.89
(`rust-version`, imposée par `aes` 0.9) ; le job CI `msrv` la vérifie avec
`cargo +1.89 test --all-targets --all-features --locked`.

Le code `unsafe` est interdit pour toutes les cibles (`[lints.rust]` dans
`Cargo.toml`). La feature `mp3` (désactivée par défaut) compile le module MP3
du laboratoire de robustesse.

## Avant une modification

- Lire `AGENTS.md` et les documents pertinents dans `docs/`.
- Garder séparés CLI, domaine, audio, DSP, stéganographie, cryptographie et
  analyse; ne créer un module que lorsqu'il a une responsabilité réelle.
- Justifier toute nouvelle dépendance et vérifier sa maintenance, sa licence
  et son périmètre. Conserver `Cargo.lock` dans le dépôt.
- Ne pas présenter une fonctionnalité planifiée comme implémentée.

## Validation

Exécuter avant de proposer un changement:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo clippy --all-targets -- -D warnings
cargo test --all-targets --all-features
cargo test --doc --all-features
cargo build --release
cargo audit
```

`cargo test --all-targets` n'exécute pas les tests de documentation, d'où la
commande `--doc` séparée. `cargo audit` s'installe avec
`cargo install cargo-audit --locked`.

Les tests créent leurs fichiers dans des répertoires `tempfile`, supprimés même
si le test panique. Les analyseurs de données non fiables (`TestPayload`,
`EmbeddedFrame`, `crypto::decrypt`, bits) ont des tests par propriétés
(`tests/properties.rs`, `proptest`).

### Vérification manuelle avec un terminal

Les tests automatiques n'ont pas de terminal : `--password-prompt` n'y est pas
exercé. Avant une livraison qui touche la saisie du mot de passe, vérifier à la
main :

```sh
printf 'secret' | freqveil encode -i in.wav -o out.wav --message-stdin --password-prompt
# saisir deux mots de passe différents : erreur, out.wav absent
# saisir deux fois le même : succès
freqveil decode -i out.wav -o dec.bin --password-prompt   # une seule saisie
cmp dec.bin <(printf 'secret')
```

Mettre à jour la documentation concernée et ajouter des tests adaptés au
comportement livré.