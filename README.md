# freqveil: audio steganography in Rust (hide encrypted data in WAV files)

[![Rust 1.89+](https://img.shields.io/badge/rust-1.89%2B-orange)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

![freqveil hides an encrypted message in a WAV file: real analyze, encode and decode output on a guitar recording](docs/assets/social-preview.png)

**freqveil** is an open-source **audio steganography** tool and Rust library:
it **hides a message or a file inside a WAV audio file**, extracts it again
with a password, reports how much data a file can hold and measures the
audio distortion and robustness of the result. The hidden data is
**encrypted with AES-256-GCM** (key derived by **Argon2id**) and embedded by
**quantization index modulation (QIM)** in the **DCT coefficients** of the
audio signal.

Website: [tomcaziot.github.io/freqveil](https://tomcaziot.github.io/freqveil/) ·
API documentation: [docs.rs/freqveil](https://docs.rs/freqveil)

It is an experimental laboratory for learning and research, not a promise of
undetectable communication: see [Known limitations](#known-limitations).

> New to digital audio, the DCT, QIM or authenticated encryption?
> [`docs/GUIDE.md`](docs/GUIDE.md) explains every step from scratch, with
> worked numbers.

## Features

- Hide text, standard input or any binary file in a **WAV PCM** file (mono or
  stereo, 8, 16, 24 or 32 bits, any sample rate).
- **Password-based encryption**: Argon2id key derivation, AES-256-GCM
  authenticated encryption, random salt and nonce, authenticated header.
- **Frequency-domain embedding**: QIM on the AC coefficients of an
  orthonormal block DCT, channel by channel, with a step relative to full
  scale.
- **Exact capacity report** (`analyze`) that matches what `encode` accepts.
- **Distortion metrics** (`compare`): MSE, SNR, level difference, maximum
  error.
- **Robustness laboratory**: bit error rate after volume change, noise,
  requantization, cropping, resampling, stereo/mono conversion and MP3.
- Safe by design: the payload is verified before writing, existing files are
  never lost, secrets are wiped from memory, no `unsafe` code, works offline.

## Requirements

- Rust 1.89 or newer (`rust-version` in `Cargo.toml`, checked by CI), with
  Cargo, rustfmt and Clippy.
- No network access is needed at run time.

## Installation

```sh
git clone https://github.com/TomCazIoT/freqveil.git
cd freqveil
cargo build --release
./target/release/freqveil --version
```

Or install the binary locally:

```sh
cargo install --path .
freqveil --version
```

## Quick start: hide a message in a WAV file

```sh
# 1. How much can this file hold?
freqveil analyze -i music.wav

# 2. Hide a message (the password is asked twice)
printf 'Meet at 10pm' | freqveil encode -i music.wav -o secret.wav \
  --message-stdin --password-prompt

# 3. Measure the distortion
freqveil compare --original music.wav --modified secret.wav

# 4. Extract the message
freqveil decode -i secret.wav -o message.txt --password-prompt
```

Real Creative Commons recordings (speech, birdsong, drums, guitar) to test
with are in [`samples/`](samples/README.md), with their licences.

## Usage

```sh
freqveil --help
freqveil <command> --help
```

### Hide data: `encode`

```sh
# A short text (visible in `ps` and the shell history: avoid for secrets)
freqveil encode -i music.wav -o secret.wav --message "Meet at 10pm" --password-prompt

# A file
freqveil encode -i music.wav -o secret.wav --file document.pdf --password-prompt

# Standard input, byte for byte (`printf` rather than `echo`: a trailing
# newline would be hidden too)
printf 'Meet at 10pm' | freqveil encode -i music.wav -o secret.wav \
  --message-stdin --password-prompt
```

Exactly one data source is required: `--message`, `--file` or
`--message-stdin`. `--message-stdin` requires `--password-prompt`, since
standard input already carries the data. Data that does not fit is refused,
never truncated.

### Extract data: `decode`

```sh
freqveil decode -i secret.wav -o extracted.bin --password-prompt
```

### Capacity: `analyze`

```sh
freqveil analyze -i music.wav
```

For example, a 3-second stereo 16-bit file at 44.1 kHz holds 32,463 bytes of
user data: 260,442 coefficient bits, minus 92 bytes of format overhead.

### Distortion: `compare`

```sh
freqveil compare --original music.wav --modified secret.wav
```

It prints the RMS levels, the MSE, the SNR and the maximum absolute sample
error. These are sample-error metrics, not a measure of perceived quality.

### Options

| Option | Commands | Meaning |
| --- | --- | --- |
| `-i`, `--input` | all but `compare` | Input WAV file |
| `-o`, `--output` | `encode`, `decode` | Output file |
| `--message <TEXT>` | `encode` | Text to hide |
| `--file <PATH>` | `encode` | File whose bytes are hidden |
| `--message-stdin` | `encode` | Data read from standard input |
| `--password-prompt` | `encode`, `decode` | Masked password prompt (asked twice by `encode`) |
| `--password-stdin` | `encode`, `decode` | Password read from standard input, trailing newlines removed, at most 4096 bytes |
| `--force` | `encode`, `decode` | Replace an existing output file |
| `--original`, `--modified` | `compare` | The two files to compare |

### Behaviour

- The password is never a command-line argument, and it must not be empty.
- An existing output is never overwritten without `--force`. Results are
  written to a temporary file in the destination directory and moved into
  place only after complete success, so a failure never destroys an existing
  file. An output equal to the input is refused, even with `--force`.
- Before writing, `encode` checks that the payload can be read back from the
  integer PCM samples. A signal too close to full scale (clipping) is refused,
  with the level reduction to apply.
- `decode` reports a missing payload before asking for the password, and
  creates the extracted file with mode `0600` on Unix.
- The password, the derived key and the data handled by the CLI are wiped from
  memory after use (`zeroize`), within the limits listed in
  [`docs/SECURITY.md`](docs/SECURITY.md).
- Diagnostics go to standard error. `analyze` and `compare` print their
  results on standard output; `decode` writes the data to `--output` only.

### Exit codes

| Code | Meaning |
| ---: | --- |
| 0 | Success |
| 1 | Error (input/output, format, capacity, password, missing payload...) |
| 2 | Invalid command line (reported by `clap`) |

## Supported audio

- WAV PCM integer, mono or stereo, 8, 16, 24 or 32 bits, any sample rate.
- IEEE float WAV and more than two channels are refused.
- The whole file is read into memory (no streaming); samples are limited to
  512 MiB as `i32`. `encode` peaks at about twice the sample size.
- MP3 is not supported by the CLI.

## Rust library

The crate is also a library; the CLI is a thin layer on top of it.

| Module | Role |
| --- | --- |
| `freqveil::audio` | `PcmAudio`: WAV PCM reading and writing, samples kept as integers |
| `freqveil::dsp` | Orthonormal DCT-II/III, block transform (rectangular or sine window), block FFT |
| `freqveil::steganography` | Bit packing, frames (`FVTP`), QIM embedding and extraction, capacity |
| `freqveil::crypto` | Encrypted container `FVCR` (Argon2id + AES-256-GCM) |
| `freqveil::pipeline` | The complete format v2 chain used by the CLI |
| `freqveil::analysis` | Signal comparison metrics |
| `freqveil::robustness` | Audio transforms and bit error rate measurements |
| `freqveil::mp3` | MP3 round trip for the robustness laboratory (Cargo feature `mp3`) |

The `mp3` feature is disabled by default: `rusty_mp3` is compiled only on
request (`--features mp3`), because the CLI never reads or writes MP3.

## Examples and measurements

```sh
cargo run --release --example dsp_error                     # DCT round-trip error
cargo run --release --example pipeline_bench                # pipeline speed, 5-minute stereo signal
cargo run --release --example robustness                    # robustness without MP3
cargo run --release --example robustness --features mp3     # robustness with MP3
```

Measured results are recorded in [`docs/ALGORITHMS.md`](docs/ALGORITHMS.md).

## FAQ

### How do I hide a secret message in an audio file?

Run `freqveil encode` on a WAV file with `--message-stdin` or `--file` and a
password. The output WAV differs only slightly from the input (SNR of about
80 dB measured on a 3-second test signal with a 12-byte message; audibility
has not been measured). `freqveil decode` with the same password gives the
message back. See [Quick start](#quick-start-hide-a-message-in-a-wav-file).

### Is the hidden message encrypted?

Yes. The data is encrypted with AES-256-GCM before it is embedded, with a key
derived from your password by Argon2id. A wrong password and a modified file
produce the same error, and no partial data is ever returned.

### Can someone tell that a file contains hidden data?

Yes, if they know `freqveil`: the frame signature is stored in the clear. The
content stays confidential, but its presence is not hidden. See
[`docs/SECURITY.md`](docs/SECURITY.md).

### Does the hidden data survive MP3 compression or a volume change?

No. This was measured: with the current fixed-step QIM, MP3, volume changes,
resampling, cropping and stereo-to-mono conversion all destroy the payload.
Very small noise (±1) and cutting the end of the file are survived. See
[`docs/ALGORITHMS.md`](docs/ALGORITHMS.md).

### How much data can a WAV file hold?

About 63 bits per 64 samples per channel, minus 92 bytes of overhead: roughly
10.6 KiB per second of 44.1 kHz stereo audio. `freqveil analyze` gives the
exact value for a file.

### Why WAV and not MP3?

Steganography in the frequency domain needs exact samples. WAV PCM is
lossless; MP3 changes the signal and, as measured, erases the payload.

## Known limitations

- The presence of a payload can be detected by anyone who knows `freqveil`
  (the frame signature is not hidden). Encryption protects the content, not
  the fact that something is hidden.
- Fixed-step QIM does not survive a volume change, resampling, cropping the
  start of the file, a stereo-to-mono down-mix or MP3 compression (measured).
- No error-correcting code: a single wrong bit makes decoding fail.
- No synchronisation search: the payload must start at the first sample.
- No quality/robustness profiles are defined.
- Quality metrics measure sample error, not perception.
- No guarantee of invisibility or of resistance to steganalysis.

## Documentation

| Document | Content |
| --- | --- |
| [`docs/GUIDE.md`](docs/GUIDE.md) | Detailed explanation of everything, for students |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Modules, data flow, design decisions |
| [`docs/FORMAT.md`](docs/FORMAT.md) | Embedded binary format, versions, compatibility |
| [`docs/ALGORITHMS.md`](docs/ALGORITHMS.md) | Mathematics, parameters and measurements |
| [`docs/SECURITY.md`](docs/SECURITY.md) | Threat model, cryptography, limits |
| [`docs/AUDIT.md`](docs/AUDIT.md) | Code audit and remediation status |
| [`samples/README.md`](samples/README.md) | Test recordings and their Creative Commons licences |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Workflow and quality commands |
| [`CHANGELOG.md`](CHANGELOG.md) | Notable changes |

## Quality checks

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo clippy --all-targets -- -D warnings
cargo test --all-targets --all-features
cargo test --doc --all-features
cargo build --release
cargo audit
```

GitHub Actions runs these checks on every push and pull request, plus a
minimum Rust version job (1.89).

## Status

The crate version is 1.1.0, which writes embedded format version 2 (see
`CHANGELOG.md`); version 1 files are still decoded. Future work
includes measured profiles, error correction, synchronisation and robustness
to lossy compression.

## License

MIT, see [`LICENSE`](LICENSE).
