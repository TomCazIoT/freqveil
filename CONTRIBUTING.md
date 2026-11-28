# Contributing

## Environment

Use stable Rust. `rust-toolchain.toml` selects the rustfmt and Clippy
components. The minimum supported version is Rust 1.89 (`rust-version`,
imposed by `aes` 0.9); the `msrv` CI job checks it with
`cargo +1.89 test --all-targets --all-features --locked`.

`unsafe` code is forbidden for every target (`[lints.rust]` in `Cargo.toml`).
The `mp3` feature (disabled by default) builds the MP3 module of the
robustness laboratory.

## Before a change

- Read `AGENTS.md` and the relevant documents in `docs/`.
- Keep the CLI, domain, audio, DSP, steganography, cryptography and analysis
  separate; only create a module when it has a real responsibility.
- Justify every new dependency and check its maintenance, licence and scope.
  Keep `Cargo.lock` in the repository.
- Never document a planned feature as if it were available.

## Validation

Run before proposing a change:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo clippy --all-targets -- -D warnings
cargo test --all-targets --all-features
cargo test --doc --all-features
cargo build --release
cargo audit
```

`cargo test --all-targets` does not run documentation tests, hence the
separate `--doc` command. Install `cargo audit` with
`cargo install cargo-audit --locked`.

Tests create their files in `tempfile` directories, removed even when a test
panics. The parsers of untrusted data (`TestPayload`, `EmbeddedFrame`,
`crypto::decrypt`, bits) have property-based tests (`tests/properties.rs`,
`proptest`).

### Manual check with a terminal

Automated tests have no terminal, so `--password-prompt` is not exercised
there. Before a release that touches password input, check by hand:

```sh
printf 'secret' | freqveil encode -i in.wav -o out.wav --message-stdin --password-prompt
# type two different passwords: error, out.wav absent
# type the same one twice: success
freqveil decode -i out.wav -o dec.bin --password-prompt   # asked once
cmp dec.bin <(printf 'secret')
```

## Documentation

The documentation is written in English. Update the relevant documents with
every behaviour change:

- `README.md`: commands, options, exit codes, limitations;
- `docs/GUIDE.md`: explanations for newcomers, when a concept or a number
  changes;
- `docs/FORMAT.md`: any change to the embedded format (and its version);
- `docs/ALGORITHMS.md`: algorithms, parameters and measurements;
- `docs/SECURITY.md`: any security-relevant change;
- `docs/ARCHITECTURE.md`: modules and data flow;
- `CHANGELOG.md`: notable changes.

Measured values must say how they were measured, so that they can be
reproduced.
