---
title: "Architecture of the Rust code"
description: "Modules, data flow and design decisions of freqveil, an audio steganography tool and library written in Rust."
---

# Architecture

## Overview

`freqveil` is one Cargo package that builds a library (`src/lib.rs`) and a
binary (`src/main.rs`). The binary only parses arguments, reads passwords,
writes files safely and prints results. All signal processing, steganography
and cryptography live in the library, which does not depend on `clap` or on
terminal output.

```text
src/
├── main.rs            binary entry point
├── cli.rs             clap commands, password input, bounded stdin, output text
├── output.rs          safe output: temporary file, atomic move, 0600 permissions
├── lib.rs             library root
├── audio.rs           PcmAudio: WAV PCM integer reading and writing
├── dsp/               transforms on in-memory f64 slices
│   ├── dct.rs         orthonormal DCT-II / DCT-III (rustdct)
│   ├── block.rs       blocks, windows, overlap-add, reconstruction
│   └── fft.rs         block FFT (experimental)
├── steganography/     bits, frames, QIM, capacity
│   ├── bits.rs        bytes <-> bits, MSB first
│   ├── payload.rs     FVTP version 1 test payload
│   ├── frame.rs       FVTP version 2 frame (carrier parameters)
│   ├── embedding.rs   QIM in block DCT coefficients
│   ├── fft_embedding.rs  QIM in block FFT coefficients (API only)
│   └── capacity.rs    capacity model of the version 1 test payload
├── crypto.rs          FVCR container: Argon2id + AES-256-GCM
├── pipeline.rs        format v2 chain shared by encode, decode and analyze
├── analysis.rs        comparison metrics (MSE, SNR, level, max error)
├── robustness.rs      transforms and bit error rate measurement
└── mp3.rs             MP3 round trip (Cargo feature `mp3` only)
```

## Dependencies between modules

```text
cli ──► pipeline ──► crypto
 │         ├──────► steganography ──► dsp
 │         └──────► audio
 ├──► analysis ──► audio
 └──► output
robustness ──► pipeline, audio, mp3 (feature)
```

There is no cycle. `dsp` knows nothing about audio files, `crypto` knows
nothing about audio, and `steganography` works on sample slices.

## Data flow

### `encode`

1. `cli` checks the password flags, then `PcmAudio::read_wav` reads the input.
2. `pipeline::capacity` computes the capacity. The declared size of the data
   (message length or file metadata) is checked **before** the data is read,
   the password asked or Argon2 run.
3. The output path is checked (`output::check_destination`): not a directory,
   not the input, not an existing file without `--force`.
4. The data is read (bounded for standard input) and the password asked
   (twice with `--password-prompt`).
5. `pipeline::encode`:
   1. `crypto::encrypt` builds the `FVCR` container (random salt and nonce,
      Argon2id key, AES-256-GCM);
   2. the container is wrapped in a version 2 `EmbeddedFrame` (`FVTP` v2);
   3. the frame bytes become bits, split into 63-bit slices, one per block,
      alternating between channels;
   4. only the leading blocks of each channel are transformed (DCT, QIM,
      inverse DCT), rounded and clamped to integers; every other sample is
      copied unchanged;
   5. the frame is read back from the integer samples. If it differs, the
      encode fails (clipping is reported with the level reduction to apply).
6. `output::PendingOutput` writes the WAV to a temporary file in the
   destination directory, then moves it into place.

### `decode`

1. The password flags are checked and the input is read.
2. `pipeline::extract_embedded` reads the 16-byte header in the version 2
   layout, then only the blocks of the announced frame. Without a version 2
   header it tries the version 1 layout. This step needs no password, so a
   missing payload is reported before Argon2 runs.
3. The password is asked and `Embedded::decrypt` authenticates and decrypts
   the container.
4. The data is written to a temporary file created with mode `0600`, then
   moved into place.

### `analyze` and `compare`

`analyze` prints `pipeline::capacity`, the same function `encode` uses, so the
announced capacity and the accepted capacity cannot drift apart. `compare`
calls `analysis::compare_audio` on two files of the same format.

## Design decisions

- **Integers end to end.** `PcmAudio` keeps samples as `i32` without scaling.
  Only the blocks that carry bits are converted to `f64`. The cost of `encode`
  and `decode` is proportional to the payload, not to the file length
  (measured in `docs/ALGORITHMS.md`).
- **Verify before writing.** `encode` does not rely on the theoretical bound
  on rounding errors: it re-extracts the frame from the integer samples it is
  about to write.
- **One capacity function.** Capacity, encoding and decoding share the
  constants of `pipeline` (block size, bits per block, overhead).
- **Versioned format.** The frame header records the carrier parameters, the
  decoder refuses parameters it does not use, and frozen reference files
  (`tests/fixtures/`) guard compatibility.
- **Fail, never guess.** Errors are explicit types defined with `thiserror`
  (`AudioError`, `DspError`, `StegoError`, `FrameError`, `CryptoError`,
  `PipelineError`, `AnalysisError`, `TransformError`, `RobustnessError`,
  `Mp3CodecError`). No error is turned into a default value.
- **Secrets are wiped.** Passwords, keys and user data in the CLI are held in
  `zeroize::Zeroizing` buffers (limits in `docs/SECURITY.md`).
- **No `unsafe`.** `unsafe_code = "forbid"` applies to every target.
- **Optional MP3.** `rusty_mp3` is only needed by the robustness laboratory, so
  it sits behind the `mp3` Cargo feature, disabled by default.

## Audio

`PcmAudio` stores the channel count (1 or 2), the sample rate, the bit depth
(8, 16, 24 or 32) and the interleaved samples. Reading limits the sample
allocation to 512 MiB. Writing refuses to overwrite a file and removes a
partial file if writing fails. `from_f64_samples` rejects out-of-range values;
`from_f64_samples_saturating` clips them and returns the number of clipped
samples.

## DSP

- `dsp::dct`: orthonormal DCT-II and DCT-III of a fixed size, computed with
  `rustdct` and scaled to the orthonormal convention.
- `dsp::block`: block analysis and synthesis with a rectangular window (no
  overlap) or a sine window (50 % overlap), overlap-add and normalisation.
- `dsp::fft`: block FFT for the experimental FFT method.

The module works on `f64` slices only and is tested without files.
`BlockDctConfig` has private fields and validating constructors: size at
least 2, hop between 1 and the size, even size for the sine window.
`DctSpectrum` keeps the original length so that synthesis restores it
exactly.

## Steganography

- `bits`: MSB-first conversion. The inverse refuses lengths that are not
  multiples of 8 and values other than 0 and 1.
- `frame`: version 2 frame (signature, version, carrier parameters, length,
  CRC-32).
- `payload` and `capacity`: version 1 test payload and its capacity model,
  used to read version 1 files and by the low-level experimental API.
- `embedding` and `fft_embedding`: QIM insertion and extraction on complete
  blocks only.

## Cryptography

`crypto::encrypt`, `crypto::encrypt_with_params` and `crypto::decrypt` build
and open the `FVCR` container. `CryptoParams` validates the Argon2id costs
before any allocation. The whole header is authenticated as associated data.
The module depends neither on the CLI nor on the DSP code.

## Robustness laboratory

`robustness::measure_pipeline` encodes data with the real format version 2
chain, applies each `Transform`, then reports the bit error rate on the frame
bits (`pipeline::extract_v2_bits`) and whether `pipeline::decode` returns the
original data. MP3 output is aligned by cross-correlation
(`align_to_reference`) before extraction. `examples/robustness.rs` runs it.

## Tests

- Unit tests next to the code (`#[cfg(test)]`), including the CLI helpers.
- Integration tests in `tests/`: CLI commands, safety (outputs, clipping,
  capacity at the limit), input sources, format compatibility with frozen
  fixtures, WAV reading and writing, DSP properties.
- Property-based tests (`tests/properties.rs`, `proptest`) on the parsers of
  untrusted data.
- Temporary files live in `tempfile` directories, removed even when a test
  panics.
