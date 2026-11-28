---
title: "Code audit report"
description: "Correctness, security and performance audit of freqveil, with the remediation status of every finding."
---

# Audit report: `freqveil` 1.0.0 (branch `First_Draft`, commit 82f382f)

> **Status on 2026-11-28:**
> - **Lot A** applied (commit `993944c`), including P0-1. Tests:
>   `tests/cli_safety.rs`.
> - **Lot B** applied (commit `a57b06d`): format v2 (separate channels,
>   relative Q, parameters in the header, inner FVTP removed, FFT id), module
>   `src/pipeline.rs`, v1 reading kept. Tests: `tests/format_compat.rs` and
>   `src/pipeline.rs`. P1-1 and items §3.6, §4 and §5 (business logic in the
>   CLI) are resolved. The clear signature (§2, detectability) is kept on
>   purpose and documented.
> - **Lot C** applied (commit `a740d48`): processing limited to the useful
>   blocks (§3.1). The output is built as `i32`, which brings the memory peak
>   from about 43 bytes/sample to about 8 bytes/sample (§3.2). Bits are only
>   materialised for the payload (§3.3). The DCT is only planned on prefixes
>   (§3.4). Measurements in `docs/ALGORITHMS.md`. WAV reading (`hound`) is now
>   the dominant cost. The FFT method, reachable only through the API, still
>   processes the whole signal.
> - **Lot D** applied (commit `b4947e9`): `zeroize` (password, key, CLI data,
>   `zeroize` features of `aes-gcm`/`argon2`), password confirmation when
>   encoding, `--message-stdin` bounded by the capacity, `thiserror`
>   everywhere (`TransformError` replaces `String`), `unsafe_code = "forbid"`,
>   optional `mp3` feature, CI (doctests, Clippy without features, MSRV,
>   `cargo audit`, cache), `tempfile` and `proptest`. Measured MSRV: **1.89**,
>   not 1.88 (imposed by `aes` 0.9.4). Tests: `tests/properties.rs`,
>   `tests/cli_input.rs`, unit tests of `src/cli.rs`. `cargo audit`
>   (2026-11-28, 1571 RustSec advisories): no vulnerability in 81 crates.
> - Not done in lot D: `#![warn(missing_docs)]`, distinct exit codes, version
>   policy (`clap`, `thiserror` not pinned), pinned toolchain, `cargo deny`,
>   `cargo-fuzz` target.
> - **Lot E** applied: P1-3 resolved. `robustness` measures the v2 chain
>   (`measure_pipeline`), without `unwrap_or_default`, with a `None` BER when
>   nothing is compared. MP3 delay compensated by cross-correlation (2209
>   frames; best case, since the reference is used). Stereo-to-mono test on a
>   real stereo signal. Table measured again in `docs/ALGORITHMS.md`.
> - Documentation pass: all documents translated to English, `docs/GUIDE.md`
>   added, README, ARCHITECTURE and SECURITY rewritten, `--help` completed.
> - Still open: the items not done in lot D above and the clear `FVTP`
>   signature (design choice).
>
> The findings below describe the code **at commit 82f382f**; line numbers
> refer to that commit.

## Context

Requested audit: read the README, AGENTS.md, CAHIER_DES_CHARGES.md and
`docs/`, then all the code (`src/`, `tests/`, `examples/`, CI), and produce a
report that makes the application more **stable**, more **correct** and more
**efficient**. Method: complete reading of the code (~3,000 lines of Rust)
against the requirements of the specification and the rules of AGENTS.md.
The `cargo` commands were **not** run during the audit (read-only mode).
Findings marked "analytical" are shown by reading the code. Each comes with a
reproduction test to write.

**Overall verdict:** the base is sound. Well-split modules, `thiserror`,
allocations bounded with `try_reserve_exact`, no `unsafe`, recognised
cryptographic primitives with AAD, known test vectors. However, the
`encode`/`decode` chain has **three correctness defects** that can produce a
stego file that is **impossible to decode**, or **lose an existing file**. The
real embedded format is not documented and several documents contradict the
code. Calling it "1.0.0 stabilised" is premature.

Legend: **P0** critical (data loss / wrong result), **P1** major, **P2** minor
/ quality.

---

## 1. Correctness and stability

### P0-1: the capacity counts the final partial block, which does not keep the bits (confirmed by a run: 4133 samples, 495 bytes announced, extraction fails on CRC)
- `src/steganography/embedding.rs:35-45` and `src/dsp/block.rs:286`
  (`block_count`, `div_ceil`): a final partial block (padded with zeros) is
  counted as 63 usable bits.
- `src/dsp/block.rs:265`: synthesis only rewrites the first `r < 64` samples
  of that block. At extraction the block is padded with zeros again, which
  gives other coefficients. The bits embedded in that block are **lost**.
- Consequence: if a file length is not a multiple of 64, `analyze` announces
  up to ~7 bytes too many. An `encode` at the limit **succeeds** but `decode`
  fails. The specification forbids it (§6 Step 6: "never announces a capacity
  higher than...").
- Tests miss it: every tested length (4096, 8192) is a multiple of 64. The
  test `tests/cli_analyze.rs` encodes at the limit but **does not decode**.
- Same defect in `src/steganography/fft_embedding.rs:29-41`.
- **Fix:** only count complete blocks (`sample_count / block_size`) for
  capacity, embedding and extraction. Test: WAV of 4096+37 samples, encode at
  maximum capacity, then decode.

### P0-2: saturation: loud audio makes the encode fail, and `--force` has already deleted the output
- `src/audio.rs:188-191`: the documentation promises clamping ("clamped").
  The code (`:211-215`) **returns an error** `SampleOutOfRange`. Music
  mastered near 0 dBFS therefore fails with an obscure message ("sample at
  index N is outside the range").
- `src/cli.rs:158-160`: with `--force`, the output is deleted **before**
  embedding and writing (`:162-169`). If an error happens afterwards, the old
  file is lost. If `--input` and `--output` are the same file, **the source
  file is lost**.
- Same problem in `decode` (`src/cli.rs:203-206`).
- **Fix:** (a) write to a temporary file in the same directory, then
  `rename` atomically, replacing only on complete success; (b) refuse
  `input == output` (compare canonical paths); (c) clamp explicitly, **then
  verify** (see P0-3) and, on failure, return a clear error ("signal too close
  to full scale: reduce the gain by X dB").

### P0-3: no verification after quantization to integer PCM
- `encode` writes the WAV without reading the payload back. The arguments of
  `docs/ALGORITHMS.md` ("error ≈ 4 < Q/2") only hold without clipping. For
  the FFT (not normalised, `src/dsp/fft.rs:129`), the rounding error in the
  frequency domain can exceed `Q/2`. The only FFT test works in `f64` and does
  not go through integer PCM.
- **Fix:** in `encode`, run `extract(stego_pcm)` in memory and compare the
  result with the payload **before** writing. The cost is negligible if
  extraction is limited to the useful blocks (§3).

### P1-1: in stereo, the DCT is applied to the interleaved L/R samples
- `src/cli.rs:135` passes `audio.to_f64_samples()` (interleaved) to `embed`.
  A "64-sample block" actually holds 32 frames mixing both channels. The high
  coefficients then represent the L/R alternation, not a frequency. This is
  inconsistent from a DSP point of view and contradicts the documentation
  ("64-sample blocks") and AGENTS §6 ("test both channels").
- A stereo-to-mono conversion destroys the payload. The "mono conversion BER
  0" figure of `docs/ALGORITHMS.md` was obtained on a **mono** signal, where
  that conversion changes nothing.
- **Fix:** separate the channels and embed channel by channel, in a
  documented order. This changes the format, hence its version (see §4).

### P1-2: decoding a file without a payload gives a misleading message
- `src/steganography/embedding.rs:128-154` reads the 32-bit length **before**
  checking the signature. On an ordinary WAV, the result is usually "embedded
  payload is truncated" instead of "no payload detected" (requirement of the
  specification, `decode`).
- **Fix:** decode the 12 header bytes and check signature, version and
  algorithm, and only then the length. In the CLI, translate the error into
  "no freqveil payload found".

### P1-3: the `robustness` module silently turns errors into default values
- `src/robustness.rs:197` and `:220` use `unwrap_or_default()`, which AGENTS
  §4 explicitly forbids. An extraction error becomes "0 bits compared" or
  "BER 1.0".
- The published results are suspicious: **three identical measurements of
  0.3992** (volume ×2, MP3 128 and MP3 64 kbps). With a volume of ×2,
  `round(2q)` is always even, so every extracted bit is 0. The BER is then
  exactly the proportion of ones in the payload. For MP3, the same value
  suggests a degenerate extraction: uncompensated encoder delay, or a
  clipping error in `src/mp3.rs:111`.
- **Fix:** propagate errors, compare the BER with chance (0.5), compensate or
  document the MP3 delay, then measure again and fix the table in
  `docs/ALGORITHMS.md`.

### P1-4: the order of operations in `encode` is costly and unfriendly
- `src/cli.rs:122-143`: the `--file` file is read entirely without a size
  limit, the password is asked, then Argon2 runs (19 MiB, about 0.1 to
  0.5 s), and only then is the capacity checked.
- **Fix:** compute the need in advance (`len + 16 + 72 + 16` bytes), check the
  capacity and `fs::metadata(file).len()` **before** asking for the password
  and encrypting.

### P2: other defects
- `src/analysis.rs:90-96`: an SNR of `0.0` when the original is silent, and a
  level difference of `0.0` when an RMS is zero, are invented values. Use
  `-inf` or `None`, then print "n/a".
- `src/steganography/fft_embedding.rs` reuses `PayloadAlgorithm::BlockDct`
  (id 0). The format therefore gives the FFT the DCT identifier.
- `decode` creates the extracted file with default permissions (0644). On
  Unix, use 0600 for secret data. Also use `create_new` to remove the race
  between `exists()` and `fs::write`.
- `read_password` (`src/cli.rs:319-325`) reads the whole standard input
  without a size limit.

---

## 2. Security

| Priority | Finding | Recommendation |
|---|---|---|
| P1 | Keys are not wiped from memory: `password: String`, `key_bytes: [u8;32]` (`src/crypto.rs:121-136`) | `zeroize` crate (`Zeroizing<String>`, `Zeroizing<[u8;32]>`), and enable the `zeroize` feature of `aes-gcm` and `argon2` |
| P1 | No password confirmation when encoding: a typo makes the data unrecoverable | Ask a second time with `--password-prompt` during `encode` |
| P1 | The message passed with `--message` is visible in `ps` and in the shell history, while the specification forbids it for the password | Add `--message-stdin`; warn in the help of `--message` |
| P1 | Detectable presence: the `FVTP` signature in the clear is the first embedded field, followed by the `FVCR` header and the Argon2 parameters in the clear. Anyone who reads the QIM parity of the first AC coefficients can **confirm** that data is present, the CRC-32 acting as an oracle | Document it in SECURITY.md now. For a v2: remove the clear signature, derive with HKDF (`hkdf`, a standard primitive) a whitening and position-permutation key, and fix the Argon2 parameters per format version |
| P2 | Unclear cryptographic error message: "AES-256-GCM operation failed" | "wrong password or corrupted data", without telling the two apart (as AGENTS §5 requires) |
| P2 | The inner `FVTP` payload (16 bytes and a CRC) is redundant, since GCM already authenticates the content | Remove it in v2, or put useful metadata in it (text/file type, sanitised name) |
| P2 | `cargo audit` and `cargo deny` have never been run (SECURITY.md admits it) | Add them to CI |

---

## 3. Efficiency and memory

1. **Only process the useful blocks (largest gain).** `embed` analyses and
   resynthesises the **whole** file, and `extract_bits`
   (`embedding.rs:106-126`) extracts every bit of the file. For 5 minutes of
   stereo at 44.1 kHz (about 26 M samples, 414,000 blocks), a 1 KiB message
   uses only about twenty blocks. It is enough to transform `ceil(bits/63)`
   blocks and copy the rest unchanged. When decoding, read 3 blocks for the
   header, then the needed blocks. The expected gain exceeds ×1000 in time and
   memory on long files; it remains to be **measured** with
   `examples/dsp_bench.rs`.
2. **Memory peak ≈ 40 bytes per sample**: `i32`, `f64` copy, spectrum,
   output, weights, then `i32` again. For 128 M samples, the announced
   512 MiB limit actually means **about 5 GiB**. Working block by block from
   `&[i32]` (see item 1) brings the peak down to about 12 bytes per sample.
   The limit announced in the README must also be corrected.
3. **Bits are stored in a `Vec<u8>` with one byte per bit** (`bits.rs`):
   iterate them on the fly.
4. `BlockDct::new` (and therefore the `rustdct` planning) is built 3 times per
   `encode` (`embedding_capacity`, `embed`, and `BlockDct::new` in
   `analyze`). Compute the capacity without planning the DCT.
5. **QIM: choose the nearest lattice point.** `embedding.rs:79-85` always
   uses `q + 1`, which biases upward and gives a maximum error of 1.5 Q.
   Choosing `q ± 1` according to the sign of the residual brings the maximum
   error down to **Q** and removes the bias. This change is **compatible
   with the current decoder**, since the parity is unchanged. Same fix in
   `fft_embedding.rs:80-85`.
6. An absolute step `Q = 16` does not have the same effect at every depth: it
   is huge in 8 bits (the 8-bit test uses an amplitude of 50) and negligible
   in 24 or 32 bits. Express Q relative to full scale and **store it in the
   header** (specification §5 requires the "parameters needed for
   extraction").

---

## 4. Embedded format and versioning

- The format actually embedded is
  **`FVTP(alg=0) { FVCR { FVTP(alg=0) { data } } }`**, that is 104 bytes of
  overhead. `docs/FORMAT.md` does **not** describe this nesting and still
  claims "no embedding... is implemented yet".
- The header holds neither the block size, nor Q, nor the channel order.
  Fixes P0-1 and P1-1, and the normalisation of Q, change the bit layout. The
  **format must therefore move to v2**, keeping v1 reading if files already
  exist.
- There is no real compatibility test: `tests/regression.rs` re-encodes then
  decodes instead of reading a **frozen reference file**. Add a small v1
  reference WAV (generated once, stored in `tests/fixtures/` with its test
  password) and check that it still decodes.

---

## 5. Architecture and code quality

- **Business logic lives in the CLI**: `src/cli.rs` itself assembles the
  payload, the encryption, the embedding and the net capacity computation,
  with the constants `72` and `16` hard-coded (`:227-228`). This breaks
  AGENTS §3. Create a `pipeline` module in the library, with
  `encode_payload(audio, data, password, params) -> PcmAudio`,
  `decode_payload(...)` and `net_capacity(...)`. `encode` and `analyze` would
  then rely on **the same function**, which guarantees their consistency, and
  the pipeline could be tested without spawning a process.
- **Duplication**: `fft_embedding.rs` almost repeats `embedding.rs` (same
  error enum, same `decode_payload_from_bits`, same block counting), and
  `fft.rs` reimplements `block_count`. Factor it out (a `CoefficientCarrier`
  trait, or shared functions).
- **Heterogeneous errors**: `analysis` and `mp3` implement `Display` by hand,
  and `robustness` uses `String`. Use `thiserror` everywhere. The CLI always
  exits with code 1: document the codes (1 usage or I/O error, 2 clap,
  possibly a distinct code for "missing payload" or "authentication").
- Add `#![forbid(unsafe_code)]` to `lib.rs` and `main.rs`, and
  `#![warn(missing_docs)]` for the public API.
- `src/steganography/mod.rs:3-6` still says "Encryption ... introduced in a
  later step".

---

## 6. Tests

Missing compared with AGENTS §7 and specification §12:
- lengths **not multiple of 64** (P0-1); encode **then decode** at maximum
  capacity;
- CLI encode and decode on **stereo**, 24 and 32 bits; **full-scale** audio
  (P0-2);
- modification of the stego WAV (one flipped coefficient) detected by the CLI;
- WAV without payload: check the error message;
- `--force` with `input == output`: the source must be kept;
- v1 reference file (§4);
- property-based tests (`proptest`, as a dev dependency) for
  `TestPayload::decode`, `bits`, `crypto::decrypt`; a `cargo-fuzz` target for
  payload decoding and WAV reading;
- **doctests are not run**: `cargo test --all-targets` excludes them. Add
  `cargo test --doc` to CI (`src/dsp/mod.rs` has an example);
- tests write to `temp_dir()` with manual cleanup, so a panicking test leaves
  files behind. Use `tempfile` (dev dependency).

---

## 7. Dependencies, toolchain, CI

- `rust-toolchain.toml` uses `stable` without a fixed version, and
  `Cargo.toml` has no `rust-version`. Yet the code uses `as_chunks`
  (Rust 1.88) and `is_multiple_of` (Rust 1.87). Declare `rust-version` and
  pin the toolchain version, so that a new Clippy lint does not break CI
  unexpectedly.
- Versions are inconsistent: most are pinned with `=`, but `clap = "4.5"` and
  `thiserror = "2.0"` are not. Choose a policy (`Cargo.lock` is enough for a
  binary) and document it.
- `rusty_mp3` is a little-used crate, only useful to the robustness
  laboratory. Putting it behind an optional `mp3` Cargo feature reduces the
  exposure and the CLI build time.
- CI: add `cargo test --doc`, `cargo audit` (or `cargo deny check`), an MSRV
  job and `Swatinem/rust-cache`.
- Release profile: add `lto = "thin"` and `codegen-units = 1` **after
  measuring**.

---

## 8. Documentation contradicting the code

| File | False or outdated statement |
|---|---|
| README.md:108-109 | "The container is not yet connected to the payload or the steganography" |
| README.md:66 | typo; the 512 MiB limit is misleading (§3.2) |
| docs/SECURITY.md:64-66 | "not yet connected... No password is asked" |
| docs/FORMAT.md:5-9 | "No embedding... is implemented yet"; the real nesting is not described |
| docs/ARCHITECTURE.md:7,20 | announces "six modules" but lists seven; "analysis not connected to the CLI" while `compare` exists |
| docs/ALGORITHMS.md:169-193 | doubtful robustness measurements (P1-3), "mono" measured on a mono signal |
| src/audio.rs:188-191 | the documentation says "clamped" while the code returns an error |
| CHANGELOG.md | "1.0.0 stabilised" while the format has no parameters and contains P0-1 |

`analyze` prints a "practical capacity" equal to the net capacity, without a
real measurement, and two ambiguous "format overhead: 16 bytes" lines. The
specification §8 asks to distinguish theoretical, practical and net
capacities.

---

## 9. Proposed remediation plan (by lot)

**Lot A: critical fixes, no format change** (P0-2, P0-3, P1-2, P1-4, nearest
QIM, documentation)
- Atomic write to a temporary file followed by `rename`, refusal of
  `input == output`, `create_new` and 0600 permissions for `decode`. Files:
  `src/cli.rs`, `src/audio.rs`.
- In-memory extraction check before writing; explicit clamping and a clear
  message.
- Signature checked before the length; "no payload" message.
- Capacity checked before the password and before Argon2.
- Nearest `q ± 1` QIM (`embedding.rs`, `fft_embedding.rs`), compatible with
  the v1 decoder.
- Documentation fixes of §8.

**Lot B: format v2** (P0-1, P1-1, §4, §3.6, and security if wanted)
- Complete blocks only, separate channels, relative Q stored in the header,
  distinct algorithm id for the FFT, inner FVTP removed. v1 reading kept.
  Files: `src/steganography/*`, `docs/FORMAT.md`, `docs/ALGORITHMS.md`.
- New `src/pipeline.rs` module, used by `encode`, `decode` and `analyze`.

**Lot C: performance** (§3.1 to 3.4): processing limited to the useful
blocks, working directly from `&[i32]`, before/after measurements with
`examples/dsp_bench.rs`.

**Lot D: hardening**: `zeroize`, password confirmation, `--message-stdin`,
`thiserror` everywhere, `forbid(unsafe_code)`, optional `mp3` feature, CI
(doctests, audit, MSRV), `tempfile`, `proptest`, reference file.

**Lot E: robustness**: fix `robustness.rs` (P1-3), compensate the MP3 delay,
add a stereo-to-mono test on a stereo signal, measure again and publish the
table again.

## Verification (for each lot)

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets && cargo test --doc
cargo build --release
cargo run --release --example robustness   # lot E
```

Manual scenarios: WAV of 4096+37 samples encoded at maximum capacity then
decoded; 24-bit stereo WAV; full-scale WAV; `encode --force` with
`-i x.wav -o x.wav`, the source staying intact; `decode` on a plain WAV, with
the "no payload" message.
