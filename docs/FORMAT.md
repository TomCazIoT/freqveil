---
title: "Embedded binary format"
description: "Byte-level description of the data freqveil hides in WAV audio: frame header, encrypted container, bit layout, capacity formula and versions."
---

# Embedded format

## Overview

`freqveil encode` writes **format version 2**. `freqveil decode` reads
versions 2 and 1. The reference code is `freqveil::pipeline`
(`src/pipeline.rs`); the version 2 frame is defined in
`src/steganography/frame.rs`.

```text
Format v2 (current encode)           Format v1 (read only)
FVTP v2 (parameters, CRC-32)         FVTP v1 (CRC-32)
└── FVCR (Argon2id + AES-256-GCM)    └── FVCR
    └── user data                        └── FVTP v1 (CRC-32)
                                             └── user data
overhead: 20 + 72 = 92 bytes         overhead: 16 + 72 + 16 = 104 bytes
```

The outer frame is stored in the clear in the signal. It lets the decoder
recognise a payload and learn its length before any Argon2 derivation. The
presence of a payload is therefore not hidden from an analyst who knows
`freqveil` (see `docs/SECURITY.md`).

All multi-byte fields are little-endian.

## Version 2 frame

| Offset | Size | Field | Value |
| ---: | ---: | --- | --- |
| 0 | 4 | Signature | `FVTP` |
| 4 | 1 | Version | `2` |
| 5 | 1 | Carrier transform | `0` = block DCT, `1` = block FFT |
| 6 | 2 | Reserved | `0` |
| 8 | 1 | `log2` of the block size | `6` (64-sample blocks) |
| 9 | 1 | Relative step `r` | `Q = 2^(bits-1-r)`; `11` (8 bits: `3`) |
| 10 | 1 | Channel layout | `0` = blocks interleaved by channel |
| 11 | 1 | Reserved | `0` |
| 12 | 4 | Data length | `u32`, bytes |
| 16 | `N` | Data | `FVCR` container |
| `16 + N` | 4 | CRC-32 | IEEE, over bytes `0..16 + N` |

Frame overhead: 20 bytes.

### Layout in the signal (v2)

1. The channels are separated (de-interleaved). Each channel is cut into
   **complete** rectangular blocks of 64 samples; a final partial block is
   never used.
2. The bit stream (bytes, MSB first) is cut into 63-bit slices, one per
   block. Slice `i` goes to channel `i mod C`, block `i div C`. Stereo order:
   block 0 L, block 0 R, block 1 L, block 1 R, ...
3. In each block, the bits occupy the AC coefficients `1..63` of the
   orthonormal DCT, by QIM with step `Q` (see `docs/ALGORITHMS.md`).

The step depends on the bit depth: `Q = max(16, 2^(bits-1-11))`, that is 16
for 8 and 16 bits, 4096 for 24 bits and 2^20 for 32 bits. The decoder
computes `Q` from the bit depth of the file it reads. It then checks that the
header parameters (transform, block size, `r`, layout) match its own. If they
do not, it returns an explicit error instead of producing wrong data.

### Validation when decoding (v2)

In this order: signature, version, known transform, zero reserved fields,
known layout, block size and step within bounds, parameters identical to the
decoder's, length consistent with the available bits, then CRC-32. The `FVCR`
container is then authenticated by AES-GCM.

## Version detection

`pipeline::extract_embedded` first reads the first 16 bytes in the version 2
layout. If the signature and version 2 are present, the version 2 frame is
decoded. Otherwise it reads the signal again in the version 1 layout
(interleaved samples, `Q = 16`). If neither finds the signature, the error is
"no freqveil payload found". For an 8- or 16-bit mono file both layouts
coincide, and the version byte decides.

## Version 1 test payload `FVTP` (API and format v1)

| Offset | Size | Field | Value |
| ---: | ---: | --- | --- |
| 0 | 4 | Signature | `FVTP` |
| 4 | 1 | Format version | `1` |
| 5 | 1 | Algorithm | `0` = block DCT, `1` = block FFT |
| 6 | 2 | Reserved flags | `0` |
| 8 | 4 | Data length | `u32`, bytes |
| 12 | `N` | Data | raw bytes |
| `12 + N` | 4 | CRC-32 | IEEE |

Fixed overhead: `HEADER_LEN + CHECKSUM_LEN = 12 + 4 = 16` bytes. The CRC-32
covers the header and the data (bytes `0..12 + N`), not itself.

### Validation when decoding (v1)

1. total length at least 16 bytes;
2. signature `FVTP`;
3. known version (`1`);
4. known algorithm id (`0` or `1`);
5. zero reserved flags;
6. declared length equal to the real length, with no missing or extra bytes;
7. matching CRC-32.

A missing, truncated, unknown-version, non-zero-flag, oversized or
wrong-CRC payload is refused. The decoder never returns partially validated
data.

### Limits of format v1

- The length is limited to `u32::MAX` bytes; the real capacity is far lower.
- The CRC-32 detects accidental changes. It is not cryptographic
  authentication: an attacker can recompute it. In `encode`, authentication
  comes from the AES-256-GCM container.
- No compression, no file name, and no carrier parameters (block size, step,
  channel layout): the last point is the main reason for version 2.
- An unknown version or algorithm is refused; no implicit compatibility is
  assumed.

### Layout in the signal (v1)

The **interleaved** samples (L, R, L, R...) are processed as one signal, in
complete 64-sample blocks, with `Q = 16` whatever the bit depth. The bits fill
the AC coefficients block after block. The `FVCR` container itself holds a
second `FVTP` v1 payload around the user data.

## Bits

Bytes are converted to bits from the most significant to the least
significant bit. For the byte `0b1010_0001`, the order is
`1, 0, 1, 0, 0, 0, 0, 1`. The inverse conversion requires a length that is a
multiple of 8 and values strictly equal to 0 or 1.

## Capacity (v2)

```text
blocks per channel = floor(frames / 64)
raw bits           = channels * blocks per channel * 63
raw bytes          = floor(raw bits / 8)
net user data      = max(0, raw bytes - 92)
```

`freqveil analyze` prints these values. An integration test encodes then
decodes at the exact announced limit, on a length that is not a multiple of
64. The estimate assumes a lossless PCM channel. A signal close to full scale
can still make the encode fail (clipping caught by the verification).

Not included: redundancy, error-correcting codes, synchronisation search.

## Synchronisation

Embedding starts at the first sample of each channel. No search is
implemented: cropping the start of the file makes the payload unreadable. The
signature is checked before the length, so a signal without a payload is
reported as such.

## Encrypted container `FVCR`

Defined by `freqveil::crypto`, independent of the frame.

| Offset | Size | Field | Value |
| ---: | ---: | --- | --- |
| 0 | 4 | Signature | `FVCR` |
| 4 | 1 | Version | `1` |
| 5 | 1 | KDF | `0` = Argon2id |
| 6 | 1 | Cipher | `0` = AES-256-GCM |
| 7 | 1 | Reserved | `0` |
| 8 | 4 | Argon2id `m_cost` | KiB |
| 12 | 4 | Argon2id `t_cost` | iterations |
| 16 | 4 | Argon2id `p_cost` | parallelism |
| 20 | 16 | Salt | random |
| 36 | 12 | Nonce | random |
| 48 | 8 | Ciphertext length | `u64`, bytes |
| 56 | `N` | Ciphertext + tag | AES-GCM, 16-byte tag |

Fixed overhead: `HEADER_LEN + TAG_LEN = 56 + 16 = 72` bytes.

The 56 header bytes, including the ciphertext length, are the associated
data (AAD) of AES-GCM. A modified header or ciphertext makes decryption fail.

Validation:

- total length at least 72 bytes;
- signature `FVCR`;
- known version, KDF and cipher;
- zero reserved field;
- Argon2id parameters within bounds and valid for Argon2 (checked before any
  allocation);
- declared length equal to the real ciphertext length;
- AES-GCM authentication.

A wrong password and a modification produce the same generic error, without
telling them apart.

## Compatibility

- Version 2: written and read.
- Version 1: read only (files produced up to commit `993944c`).
- Any other version is refused explicitly.
- The reference files `tests/fixtures/v1_*.wav` and `v2_*.wav` are decoded by
  `tests/format_compat.rs`; they must never be regenerated.
- The low-level API `steganography::embed`/`extract` (`FVTP` v1 payload on a
  single signal) remains available for experiments. The CLI and the
  robustness laboratory use `pipeline` (format v2).
