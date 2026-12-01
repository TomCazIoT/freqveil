# Changelog

Notable changes to the project are recorded here.

## [Unreleased]

### Website

- New design for the GitHub Pages site, replacing the Cayman theme with the
  site's own layouts (`docs/_layouts/`, `docs/_includes/`) and stylesheet
  (`docs/assets/css/site.css`). Dark and light colour schemes follow the
  visitor's system setting; no external font or script is loaded.
- Landing page `docs/index.html` (was `docs/index.md`): animated hero, replay
  of the real terminal session shown in the social preview, the pipeline in
  six steps, figures labelled as computed or measured, the measured
  robustness table summarised as recovered / lost, and an interactive QIM lab
  that embeds a typed message in the DCT coefficients of a synthetic 16-bit
  signal with the format v2 rule (no encryption in the browser), with a
  selectable step and added noise.
- Documentation pages: navigation sidebar, "On this page" list built from the
  headings, copy buttons on code blocks, link to edit the page on GitHub.
- `jekyll-relative-links` declared in `docs/_config.yml`; the list of
  documentation pages lives in `doc_pages` there.

### Tests

- Fixed an intermittent CI failure (`overwrite_requires_force`): the CLI
  refuses an existing output before reading standard input, so the test could
  write the password into a closed pipe and panic on `BrokenPipe`. The
  password helpers of `tests/cli_encode_decode.rs`, `tests/cli_analyze.rs`
  and `tests/regression.rs` now accept a broken pipe and still fail on any
  other write error; the exit status is checked as before.

## [1.1.0] - 2026-11-28

### Discoverability

- GitHub Pages site built from `docs/`: `docs/_config.yml` (Cayman theme,
  `jekyll-seo-tag`, `jekyll-sitemap`), landing page `docs/index.md`,
  `docs/robots.txt`, and a title and description in the front matter of every
  documentation page.
- Crate-level documentation in `src/lib.rs` (docs.rs landing page) with a
  tested example.
- `Cargo.toml`: `homepage`, `documentation`, docs.rs built with all features.
- `CITATION.cff` for the GitHub "Cite this repository" button.
- Social preview image `docs/assets/social-preview.png` (1280×640), built
  from real command output by `scripts/make_social_preview.py`; used as the
  site's Open Graph image and at the top of the README.
- Version 1.1.0: first release writing embedded format version 2.

### Test samples

- New `samples/` folder: five real recordings from Wikimedia Commons (four
  CC0, one CC BY 3.0) in mono and stereo, 24 to 48 kHz, with licences,
  attribution and SHA-1 checksums in `samples/README.md`. Each one was encoded
  at full capacity and decoded successfully.

### Documentation

- The whole documentation is now in English.
- New `docs/GUIDE.md`: a detailed, student-level explanation of digital audio,
  the DCT, QIM, the embedded format, the cryptography, the pipeline and the
  robustness measurements, with worked numbers.
- `README.md` rewritten: features, quick start, options table, exit codes,
  supported audio, library modules, FAQ, documentation index.
- `docs/ARCHITECTURE.md`: source tree, module dependencies, data flow of every
  command and design decisions.
- `docs/SECURITY.md`: explicit threat model; stale mention of the inner
  `FVTP` payload removed.
- `docs/FORMAT.md`: the robustness laboratory uses format v2, not the v1 API.
- `--help`: every option of `decode`, `analyze` and `compare` is described.
- `Cargo.toml`: `keywords`, `categories` and `repository` for crates.io.

### Robustness (audit lot E)

- `robustness::measure_pipeline` replaces `measure_dct`: it measures the real
  v2 chain (encryption, frame, per-channel QIM) instead of the v1 API.
- No error is turned into a default value any more: an encode failure is
  propagated (`RobustnessError`), a transform or extraction failure is
  recorded, and the BER is `None` ("n/a") when no bit was compared, instead of
  1.0.
- Richer results: clipped samples, compensated delay, embedded bits, decode
  error.
- Transforms saturate instead of failing and count the clipped samples.
  `mp3::mp3_roundtrip` returns `(PcmAudio, clipped)`.
- MP3 delay compensated by cross-correlation
  (`robustness::align_to_reference`): 2209 frames measured with `rusty_mp3`.
  The mono MP3 128 kbps BER goes from 0.3992 (artefact) to 0.03-0.05.
- New `pipeline::extract_v2_bits` (raw frame bits, for measurement).
- The `robustness` example measures a mono and a real stereo signal, and adds
  the conversion to stereo. The table in `docs/ALGORITHMS.md` was measured
  again (5 runs): the stereo-to-mono conversion destroys the v2 payload.

### Hardening (audit lot D)

- Memory wiping with `zeroize`: password, derived key and CLI data in
  `Zeroizing` buffers; `zeroize` features of `aes-gcm` and `argon2` enabled.
  The key is no longer copied into an intermediate `Key`. Limits in
  `docs/SECURITY.md`.
- `encode --password-prompt` asks for confirmation and stops without writing
  anything if the two entries differ.
- New `encode --message-stdin` option: data read from standard input, byte for
  byte, bounded by the capacity (refused, never truncated). Requires
  `--password-prompt`. The help of `--message` warns that it is visible in
  `ps`.
- A missing or repeated data source is now refused by `clap` (exit code 2
  instead of 1).
- The password flags are checked before the WAV is read.
- `--password-stdin`: unchanged semantics (trailing `\n` then `\r` removed),
  now tested.
- `thiserror` for `AnalysisError`, `Mp3CodecError` and the new
  `TransformError` (robustness), which replaces `String` errors.
- `unsafe` code forbidden in the whole crate (`[lints.rust] unsafe_code =
  "forbid"`).
- Optional Cargo feature `mp3` (disabled by default): `freqveil::mp3`,
  `Transform::Mp3` and `rusty_mp3` are only compiled on request.
- `rust-version = "1.89"`: measured minimum, imposed by `aes` 0.9.4 (the code
  alone needs 1.88).
- CI: Clippy with and without features, `--all-features` tests, documentation
  tests, MSRV 1.89 job, `cargo audit`, `Swatinem/rust-cache`.
- Tests: `tempfile` directories instead of `temp_dir()` with manual cleanup;
  `proptest` property tests (`tests/properties.rs`); CLI tests of the data
  sources (`tests/cli_input.rs`); CLI unit tests.
- New dependencies: `zeroize`; for development `tempfile` and `proptest`
  (without the `fork` and `timeout` features).

### Performance (audit lot C)

- `encode` only transforms the blocks that carry the payload; the other
  samples are copied bit for bit. The output is built directly as `i32`,
  without a full `f64` copy of the signal.
- `decode` and `steganography::extract` read the header, then only the blocks
  of the announced payload.
- Measured on a 5-minute stereo WAV: `encode` goes from 3.1 s to 0.8 s and from
  1,140 MiB to 206 MiB; `decode` from 1.1 s to 0.5 s and from 432 MiB to
  124 MiB.
- New `pipeline_bench` example.

### Embedded format version 2 (audit lot B)

- `encode` writes format v2; `decode` reads versions 2 and 1.
- Channels processed separately: the DCT no longer mixes interleaved L/R
  samples. Blocks alternate between channels (block 0 L, block 0 R, ...).
- QIM step relative to full scale: `Q = max(16, 2^(bits-12))`, that is 16 in
  16 bits and 4096 in 24 bits. A v2 file in 24 bits survives a conversion to
  16 bits.
- 16-byte v2 header: transform, block size, relative step, channel layout. The
  decoder refuses incompatible parameters.
- Inner `FVTP` payload removed, redundant with GCM. The overhead goes from 104
  to 92 bytes, and the net capacity grows by 12 bytes.
- New library module `freqveil::pipeline`, shared by `encode`, `decode` and
  `analyze`.
- Algorithm id `1` (`BlockFft`) for the FFT method.
- Frozen v1 and v2 reference files (`tests/fixtures/`) and compatibility test
  `tests/format_compat.rs`.

### Audit fixes (lot A)

Fixes from the audit (`docs/AUDIT.md`, lot A), without changing format v1.

- Fix: the capacity no longer counts the final partial block, which could not
  carry bits. `analyze` announced up to 7 bytes too many, and an encode at the
  limit produced an undecodable file.
- Fix: a failing `encode` or `decode` with `--force` no longer deletes the
  existing output. Writing goes through a temporary file moved into place
  after success. `--output` equal to `--input` is refused.
- `encode` checks the extraction from the integer PCM samples before writing.
  A clipped signal gives an explicit message with the level reduction to
  apply.
- `encode` checks the capacity before reading the file, asking for the
  password and running Argon2.
- `decode` detects a missing payload (signature checked before the length)
  before asking for the password, and creates the extracted file with mode
  `0600` on Unix.
- QIM: the coefficient moves to the nearest neighbour of the right parity.
  The maximum distortion goes from 1.5 Q to Q, without bias. The change is
  compatible with the decoder.
- Clearer decryption message: "wrong password or corrupted data".
- `PcmAudio::from_f64_samples_saturating` added; the documentation of
  `from_f64_samples` now matches its behaviour (error out of range), and the
  spec is validated before the range is computed.
- The password read from standard input is limited to 4096 bytes.
- Documentation fixed: README, FORMAT (real nesting of the layers), SECURITY
  (detectable presence), ARCHITECTURE, ALGORITHMS (measurements redone).

## [1.0.0] - Stabilised version

- CLI with `encode`, `decode`, `analyze` and `compare`.
- WAV PCM integer reading and writing, mono/stereo, 8, 16, 24 and 32 bits.
- Orthonormal DCT and block transform with rectangular or sine window.
- Experimental block Fourier transform.
- Versioned `FVTP` test payload with CRC-32.
- QIM embedding and extraction in DCT or FFT coefficients.
- Argon2id/AES-256-GCM encrypted container with bounded parameters.
- Gross, net and byte/KiB capacity analysis.
- Signal comparison with MSE, SNR, level difference and maximum error.
- Synthetic robustness suite and MP3 study with `rusty_mp3`.
- Documentation of the architecture, algorithms, format and security.

## [0.1.0] - Initialisation

- Cargo skeleton for `freqveil`.
- Help and version options.
- CLI tests and CI checks.
- No audio or steganography processing yet.
