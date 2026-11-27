# Contribuer

## Environnement

Utiliser Rust stable. Le fichier `rust-toolchain.toml` sélectionne les
composants rustfmt et Clippy.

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
cargo test --all-targets
cargo build --release
```

Mettre à jour la documentation concernée et ajouter des tests adaptés au
comportement livré.