---
title: "Security model and cryptography"
description: "Threat model of freqveil: Argon2id key derivation, AES-256-GCM authenticated encryption, memory wiping and the limits of audio steganography."
---

# Security

## Threat model

`freqveil` aims to protect the **confidentiality and integrity** of hidden
data against someone who obtains the stego WAV file but not the password:

- they must not learn anything about the content without the password, other
  than its length;
- any modification of the content or of the cryptographic header must be
  detected, never silently accepted.

It does **not** aim to:

- hide the **presence** of a payload from someone who knows `freqveil` (the
  frame signature is in the clear, see [Limitations](#limitations));
- resist steganalysis in general;
- survive lossy processing (MP3, resampling, volume change...); this is
  measured in `docs/ALGORITHMS.md`;
- protect against an attacker who controls the machine running `freqveil`
  (memory inspection, keylogger, swap analysis).

Steganography does not replace encryption, and encryption does not make the
presence of data invisible. No absolute security guarantee is given.

## Key derivation

- Algorithm: Argon2id, version `0x13`.
- Salt: 16 random bytes, new for every encryption.
- Output: 32 bytes, used as the AES-256 key.
- Default parameters: `m = 19456` KiB, `t = 2`, `p = 1`.
- Accepted bounds: `m <= 262144` KiB, `1 <= t <= 10`, `1 <= p <= 16`, plus
  Argon2's own constraints (`m >= 8 * p`).
- The parameters read from a file are validated before any large allocation.
  An invalid parameter is an error, without derivation.

## Encryption

- Algorithm: AES-256-GCM (`aes-gcm` crate).
- Nonce: 12 random bytes.
- Associated data: the whole container header, ciphertext length included.
- Tag: 128 bits, produced and checked by AES-GCM.

Nonce reuse with the same key is avoided because the salt and the nonce are
both random for every encryption: each encryption uses a new key and a new
nonce. The collision probability is negligible for the intended volumes; no
other counter-measure is implemented.

Salt and nonce come from the operating system generator (`getrandom`).

## Container format

Documented in `docs/FORMAT.md`: signature, version, algorithm ids, Argon2id
parameters, salt, nonce, ciphertext length, ciphertext and tag. The header is
authenticated as AAD. A wrong password and a modified ciphertext or header
produce the same generic error ("wrong password or corrupted data"), without
revealing the cause.

## Format version 2

Format version 2 removed the inner `FVTP` payload, redundant with GCM
authentication. The outer version 2 frame records the carrier parameters. It
is not authenticated by AES-GCM, but it is protected by a CRC-32 and the
decoder refuses parameters that differ from its own. Changing these fields
can at worst prevent decoding; it cannot make unauthenticated data accepted,
since the `FVCR` container is still verified by AES-GCM.

## Verification

- Argon2id known vector (password `password`, salt `somesalt`, `m = 65536`,
  `t = 2`, `p = 1`);
- AES-256-GCM known vector (NIST, empty plaintext);
- round trip with default and custom parameters;
- wrong password;
- modified ciphertext and header;
- invalid or truncated headers, including every truncation of a valid
  container (property test);
- parameter bounds;
- the parsers of untrusted data never panic on random input (property tests
  in `tests/properties.rs`).

These tests check the integration, not resistance to a real attack.

## Passwords and secrets in the CLI

- The password is read from a masked prompt (`--password-prompt`) or from
  standard input (`--password-stdin`, at most 4096 bytes). It is never a
  command-line argument, never printed and never logged. An empty password is
  refused.
- When encoding, `--password-prompt` asks for the password twice: a typo would
  make the data unrecoverable. `--password-stdin` does not (scripted use).
- Text passed with `--message` is visible in the process list and in the
  shell history. For sensitive content, use `--message-stdin` or `--file`.

## Output files

- `encode` and `decode` first write to a temporary file in the destination
  directory. The file is moved into place only after complete success: with a
  hard link without `--force` (which never overwrites anything), or with
  `rename` with `--force`. A failure therefore never destroys an existing
  file.
- An output equal to the input is refused, even with `--force`.
- The file extracted by `decode` is created with mode `0600` on Unix.
- `encode` checks that the payload can be read back from the integer PCM
  samples before writing.

## Supply chain

- `cargo audit` (RustSec database) runs in CI. On 2026-11-28 it reported no
  vulnerability in the 81 locked crates. `cargo deny` (licences, sources) is
  not configured yet.
- `Cargo.lock` is committed; most dependencies are pinned with `=`.
- `unsafe` code is forbidden in the crate (`unsafe_code = "forbid"`); the
  dependencies do contain some.
- The MP3 codec `rusty_mp3`, not widely used, is compiled only with the `mp3`
  feature and only serves the robustness laboratory: the CLI does not include
  it.

## Limitations

- **Detectable presence.** The `FVTP` signature, the length and the `FVCR`
  header (signature, Argon2id parameters, salt, nonce) are embedded in the
  clear, in coefficient order. Anyone who knows the algorithm can read the QIM
  parity of the first AC coefficients and confirm that a payload is present;
  the CRC-32 acts as a confirmation oracle. The content stays confidential,
  its presence does not. Removing the clear signature would require a
  key-derived whitening and position permutation, and would remove the
  "no payload found" message given before the password is asked.
- **Partial memory wiping.** The password, the derived key and the data read
  or extracted by the CLI are held in `Zeroizing` buffers (`zeroize` crate),
  wiped when released. `aes-gcm` and `argon2` are built with their `zeroize`
  feature, which wipes the AES state and the Argon2 blocks. Not wiped: the
  intermediate copies made by `rpassword`, by `clap` (the `--message` text) and
  by the allocator when a buffer grows, the decrypted plaintext inside
  `pipeline` before it is returned, and pages written to swap or to a core
  dump. Wiping shortens the exposure window; it does not remove it.
- **Length leak.** The ciphertext length, hence the data length, is visible.
- **No forward secrecy.** Anyone who later learns the password can decrypt
  every file encoded with it.
