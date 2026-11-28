---
title: "Audio steganography explained: a detailed guide"
description: "Learn audio steganography from scratch: digital audio, the DCT, quantization index modulation, AES-GCM and Argon2id, with worked numbers and exercises."
---

# Understanding freqveil: a detailed guide

This guide explains, from scratch, everything `freqveil` does: digital audio,
the discrete cosine transform, quantization index modulation, the embedded
format, the cryptography, the complete pipeline and the robustness
measurements. It assumes you can program and that sums and cosines do not
scare you. You do not need any background in signal processing or
cryptography.

Every number in this guide was computed or measured with the code in this
repository. When something is an estimate or a best case, the guide says so.

Contents:

1. [The problem: hiding versus locking](#1-the-problem-hiding-versus-locking)
2. [Digital audio in five minutes](#2-digital-audio-in-five-minutes)
3. [From time to frequency: the DCT](#3-from-time-to-frequency-the-dct)
4. [Hiding one bit: quantization index modulation](#4-hiding-one-bit-quantization-index-modulation)
5. [From bytes to blocks: layout and capacity](#5-from-bytes-to-blocks-layout-and-capacity)
6. [The embedded format: layers like an onion](#6-the-embedded-format-layers-like-an-onion)
7. [The cryptography](#7-the-cryptography)
8. [The whole pipeline, step by step](#8-the-whole-pipeline-step-by-step)
9. [Measuring distortion](#9-measuring-distortion)
10. [Measuring robustness](#10-measuring-robustness)
11. [What freqveil does not protect](#11-what-freqveil-does-not-protect)
12. [A tour of the code](#12-a-tour-of-the-code)
13. [Try it yourself](#13-try-it-yourself)
14. [Glossary](#14-glossary)

---

## 1. The problem: hiding versus locking

Two different ideas are often confused:

- **Cryptography** makes a message *unreadable*. Everyone can see that you
  sent a locked box, but nobody can open it without the key.
- **Steganography** makes a message *unnoticed*. The message travels inside
  something innocent (a picture, a song) so that nobody suspects it exists.

They answer different threats, so `freqveil` combines them: it first
**encrypts** your data with a password, then **hides** the encrypted bytes in
an audio file. If someone finds the hidden bytes, they still cannot read
them.

Be precise about what "hidden" means here. `freqveil` is a laboratory: it
writes a recognisable signature in front of the hidden data, so anyone who
knows `freqveil` can tell that a file carries a payload (section 11 explains
why). The content stays secret; the fact that something is hidden does not.

The words used throughout:

| Word | Meaning |
| --- | --- |
| **cover** | the original audio file |
| **payload** | the data you hide (after encryption and framing) |
| **stego file** | the cover with the payload inside |
| **embed / extract** | put the payload in / take it out |

## 2. Digital audio in five minutes

### Samples and sample rate

Sound is a pressure wave. A microphone turns it into a voltage that varies
over time. A computer cannot store a continuous curve, so it measures the
voltage at regular instants: each measurement is a **sample**. The number of
samples per second is the **sample rate**. CD audio uses 44,100 samples per
second (44.1 kHz).

The sampling theorem says that a sample rate of `fs` can represent
frequencies up to `fs / 2` (the *Nyquist frequency*). At 44.1 kHz that is
22.05 kHz, just above the limit of human hearing (about 20 kHz, less with
age).

### Bit depth and full scale

Each sample is stored as an integer. The **bit depth** is the number of bits
of that integer. In 16 bits, a sample is a signed integer from −32,768 to
32,767. The largest magnitude, 32,768, is called **full scale**. Louder than
full scale cannot be stored: such values are cut to the limit, which is
called **clipping** and sounds like a harsh distortion.

`freqveil` supports 8, 16, 24 and 32 bits. A 24-bit sample goes from
−8,388,608 to 8,388,607: the same sound is described with 256 times finer
steps than in 16 bits.

### Channels and frames

A stereo file has two **channels**, left (L) and right (R). A WAV file stores
them **interleaved**: L, R, L, R... One L/R pair is a **frame**. So:

```text
3 seconds of stereo at 44.1 kHz
  = 3 × 44,100 = 132,300 frames
  = 132,300 × 2 = 264,600 samples
```

`freqveil analyze` prints exactly these numbers for such a file.

### WAV PCM

**PCM** (pulse-code modulation) just means "the samples, stored as they are".
A WAV PCM file is a small header (channels, sample rate, bit depth) followed by
the raw samples. It is **lossless**: you get back exactly the integers that
were written. MP3, by contrast, throws information away to save space. This
is why `freqveil` works on WAV PCM: hiding bits requires exact samples.

In the code, `PcmAudio` (`src/audio.rs`) holds the channel count, the sample
rate, the bit depth and the interleaved samples as `i32`, without any scaling.

## 3. From time to frequency: the DCT

### Why change domain?

A list of samples describes the sound **over time**. The same sound can be
described as a **sum of oscillations** of different frequencies: a low hum
plus a medium tone plus a high hiss. A transform that converts between the two
descriptions lets us work "in frequency". `freqveil` hides bits in the
frequency description, then converts back to samples.

### The discrete cosine transform

`freqveil` cuts each channel into **blocks of N = 64 samples** and applies the
**DCT-II** to each block. For a block `x[0..N-1]`, the coefficients are:

```text
X[0] = sqrt(1/N) * sum_{n=0}^{N-1} x[n]
X[k] = sqrt(2/N) * sum_{n=0}^{N-1} x[n] * cos(pi * (n + 1/2) * k / N),   k = 1..N-1
```

Read it as: "how much does the block look like a cosine that oscillates `k`
half-times over the block?" Each `X[k]` is a **coefficient**:

- `X[0]` is proportional to the average of the block. It is called the **DC**
  coefficient (from "direct current", a constant).
- `X[1]` to `X[63]` are the **AC** coefficients, one per frequency.

Coefficient `k` corresponds roughly to the frequency `k × fs / (2N)`. At
44.1 kHz with `N = 64`:

```text
k = 1   ->  44,100 / 128       ≈    345 Hz
k = 63  ->  63 × 44,100 / 128  ≈ 21,705 Hz
```

**Tiny example.** Take `N = 4` and the constant block `x = [1, 1, 1, 1]`.
Then `X[0] = sqrt(1/4) × 4 = 2`, and every AC coefficient is 0, because a
constant does not oscillate. Only the DC coefficient is non-zero.

### Going back: the inverse DCT

The DCT-III, with the matching factors, rebuilds the block exactly:

```text
x[n] = sqrt(1/N) X[0] + sqrt(2/N) * sum_{k=1}^{N-1} X[k] * cos(pi * (n + 1/2) * k / N)
```

The factors `sqrt(1/N)` and `sqrt(2/N)` make the transform **orthonormal**.
Geometrically, the DCT is a rotation of the block in a 64-dimensional space:
lengths are preserved. Two consequences matter for us:

1. **Energy is preserved:** `sum x[n]^2 = sum X[k]^2`.
2. **Errors keep their size:** changing one coefficient by `d` changes the
   block by a vector of length exactly `d`.

`freqveil` measures the round-trip error of its DCT at around `1e-16`, the
precision of floating-point numbers (`cargo run --release --example dsp_error`).

### Why blocks, and why "complete" blocks only

Short blocks let the payload sit in a small part of the file: a 12-byte
message only touches the first 10 milliseconds of a stereo file. The blocks do
not overlap (a *rectangular window*).

A file rarely has a length that is a multiple of 64. The last, partial block
cannot carry bits: when the file is read back, it would be padded with zeros,
which gives different coefficients. `freqveil` therefore only uses
**complete** blocks. (An early version counted the partial block and could
announce up to 7 bytes too many; see `docs/AUDIT.md`, P0-1.)

## 4. Hiding one bit: quantization index modulation

### The idea: a grid with two colours

Pick a step `Q` and draw a grid on the number line: `..., -16, 0, 16, 32, 48,
...` for `Q = 16`. Number the grid points: point `q` sits at `q × Q`. Colour
even-numbered points "0" and odd-numbered points "1".

To hide bit `b` in a coefficient `c`, move `c` to the **nearest grid point of
colour `b`**. To read the bit, find the nearest grid point and look at its
colour. This is **quantization index modulation** (QIM): the bit lives in the
*parity of the quantization index*.

```text
embed:    q = round(c / Q)
          if q mod 2 != b:
              q = q + 1   if c / Q >= q   (move towards the residual)
              q = q - 1   otherwise
          c' = q × Q

extract:  b = round(c' / Q) mod 2
```

### Worked example

`c = 37.3`, `Q = 16`. Then `c / Q = 2.33`, so `q = 2` (even, colour 0).

- To hide **0**: `q = 2` already has the right colour, `c' = 32`. The
  coefficient moved by 5.3.
- To hide **1**: `q` must become odd. `c / Q = 2.33 >= 2`, so `q = 3` and
  `c' = 48`. The coefficient moved by 10.7.

The change is never larger than `Q`: the target is at most one grid point
away. (Always moving to `q + 1` would allow changes up to `1.5 Q`, and would
push every coefficient upwards; choosing the side of the residual avoids both.)

### Why it survives small changes

Suppose `c' = 48` (bit 1) and something adds noise `e` to the coefficient. The
extractor computes `round((48 + e) / 16)`. It still finds 3, so still bit 1,
as long as `|e| < Q / 2 = 8`. With `e = 3`: `51 / 16 = 3.19 -> 3`, correct.
With `e = 9`: `57 / 16 = 3.56 -> 4`, wrong. **QIM tolerates any disturbance
smaller than half a step.**

### Why it survives being stored as integers

After embedding, the inverse DCT gives real numbers, which must be rounded to
integers to be written in the WAV file. Each rounding error `e[n]` is at most
`1/2`. How much can that move a coefficient? The coefficient error is
`sum_n e[n] * phi_k[n]`, where `phi_k` is the cosine basis vector of
coefficient `k` (length 1). By the Cauchy-Schwarz inequality:

```text
|sum_n e[n] phi_k[n]| <= (1/2) * sum_n |phi_k[n]| <= (1/2) * sqrt(N) * 1 = (1/2) * 8 = 4
```

The worst case is 4, below the tolerance of 8. So rounding can never flip a
bit, **provided no sample is clipped**. That proviso is real: a loud file can
exceed full scale after embedding. `freqveil` does not trust the theory there;
it reads the payload back from the integer samples before writing anything,
and refuses with the level reduction to apply if that fails.

This is also why `Q` is never smaller than 16 for 64-sample blocks: with
`Q = 8`, the tolerance would be 4, exactly the worst rounding error.

### Why it breaks under a volume change

Multiply the signal by 0.5. Our coefficient `c' = 48` becomes 24, and
`24 / 16 = 1.5` rounds to 2: even, bit 0. Wrong. A volume change rescales the
whole grid, and the decoder still uses the old step. Fixed-step QIM is **not
scale invariant** (section 10 has the measurements).

### A step relative to full scale

`Q = 16` is tiny in 24 bits (where full scale is 8,388,608) and enormous in
8 bits (full scale 128). `freqveil` therefore uses a step relative to full
scale:

```text
Q = max(16, 2^(bits - 1 - 11))
```

That gives 16 in 8 and 16 bits, 4096 in 24 bits, and 2^20 in 32 bits. In
16 bits and above, `Q` is `2^-11` of full scale, about −66 dB. A nice side
effect: converting a 24-bit stego file to 16 bits divides everything by 256,
which turns `Q = 4096` into exactly `Q = 16`, the step a 16-bit decoder
expects. The payload survives that conversion (this is tested). In 8 bits the
floor of 16 is one eighth of full scale, so embedding is very audible there.

### Which coefficients?

All 63 AC coefficients of every block carry one bit each: 63 bits per block.
The DC coefficient is left alone so that the average level of a block does not
drift. This choice maximises capacity; it is **not** tuned for inaudibility.
Spreading changes from 345 Hz to 21.7 kHz means some of them fall where the
ear is sensitive.

## 5. From bytes to blocks: layout and capacity

### Bytes to bits

Each byte becomes 8 bits, **most significant bit first**. The byte
`0b1010_0001` becomes `1, 0, 1, 0, 0, 0, 0, 1`.

### Bits to blocks and channels

The bit stream is cut into slices of 63 bits, one slice per block. Slices go
to the channels in turn:

```text
slice 0 -> block 0 of L     slice 1 -> block 0 of R
slice 2 -> block 1 of L     slice 3 -> block 1 of R    ...
```

Each channel is processed **separately**: its samples are taken out of the
interleaved stream, transformed, modified and put back. An early format
(version 1) ran the DCT on the interleaved L, R, L, R stream, so each "block"
mixed both channels; its "frequencies" mostly described the difference between
left and right, which makes no sense. Format version 2 fixed that.

### Capacity

```text
blocks per channel = floor(frames / 64)
raw bits           = channels × blocks per channel × 63
raw bytes          = floor(raw bits / 8)
user bytes         = raw bytes − 92
```

The 92 bytes are the format overhead (section 6). For 3 seconds of stereo at
44.1 kHz:

```text
blocks per channel = floor(132,300 / 64)  = 2,067     (the last 12 frames are unused)
raw bits           = 2 × 2,067 × 63       = 260,442
raw bytes          = floor(260,442 / 8)   = 32,555
user bytes         = 32,555 − 92          = 32,463
```

That is roughly 10.6 KiB per second of CD-quality stereo. `freqveil analyze`
prints exactly this computation, and `encode` uses the same function, so the
announced capacity is the accepted capacity. Data that does not fit is
**refused**, never silently truncated.

## 6. The embedded format: layers like an onion

The bits embedded in the audio are not your raw data. They are an onion of
layers, each with one job:

```text
FVTP frame, version 2         (20 bytes: in the clear, lets the decoder find the payload)
└── FVCR container            (72 bytes: Argon2id parameters, salt, nonce, tag)
    └── your data             (encrypted)
```

### The frame (`FVTP` version 2)

| Bytes | Field | Why it is there |
| --- | --- | --- |
| 4 | signature `FVTP` | recognise a payload |
| 1 | version `2` | evolve the format without breaking old files |
| 1 | transform (0 = DCT) | the decoder checks it uses the same carrier |
| 2 | reserved (0) | room for later |
| 1 | `log2` of the block size (6) | idem |
| 1 | relative step `r` (11) | idem |
| 1 | channel layout (0) | idem |
| 1 | reserved (0) | room for later |
| 4 | data length | know how many bits to read |
| N | data | the encrypted container |
| 4 | CRC-32 | detect accidental corruption |

The decoder first reads only the 16 header bytes (128 bits, which fit in 3
blocks), checks the signature, the version and the parameters, then reads
exactly the number of bits the length announces. If the signature is not
there, it says "no freqveil payload found", **before asking for a password**.

A **CRC-32** is a 32-bit checksum computed from the bytes. Change any single
bit and the checksum changes, so accidental damage is detected. But anyone can
recompute a CRC after modifying the data: it detects accidents, **not
attacks**. Protection against attacks is the job of the next layer.

### The container (`FVCR`)

The container holds what the decoder needs to rebuild the key and check the
data: the Argon2id parameters (12 bytes), the salt (16), the nonce (12), the
ciphertext length (8), plus a signature, a version and algorithm ids (8). That
is a 56-byte header, followed by the ciphertext and a 16-byte authentication
tag: 72 bytes of overhead. With the 20-byte frame, the total overhead is
**92 bytes**.

### Versions

`encode` writes version 2. `decode` also reads version 1, the earlier format.
Four frozen reference files (`tests/fixtures/`) are decoded by the tests on
every run, so a change that breaks old files is caught immediately.

## 7. The cryptography

`freqveil` does not invent any cryptography. It assembles two standard,
audited building blocks.

### From a password to a key: Argon2id

AES-256 needs a key of exactly 256 random-looking bits. A password is short
and guessable. A **key derivation function** (KDF) stretches the password into
a key. A plain hash would be too fast: an attacker could try billions of
passwords per second. **Argon2id** is deliberately slow and, crucially,
**memory-hard**: each attempt needs a large amount of memory, which makes
massive parallel guessing on GPUs or dedicated chips expensive.

`freqveil` uses `m = 19,456 KiB` (19 MiB of memory), `t = 2` passes and
`p = 1` lane, the defaults of the `argon2` crate. These parameters are stored
in the container, so they can be raised later without breaking old files. The
decoder checks them against upper bounds **before** allocating anything: a
crafted file cannot make it reserve gigabytes of memory.

### The salt

Before deriving, `freqveil` draws 16 random bytes, the **salt**, from the
operating system, and mixes them in. The same password therefore gives a
different key for every file, and an attacker cannot precompute a table of
"password -> key". The salt is not secret; it is stored in the container.

### Encrypting and authenticating: AES-256-GCM

**AES-256-GCM** does two things at once:

1. **Encryption**: AES in counter mode produces a key stream from the key and
   a 12-byte **nonce** ("number used once"), and XORs it with your data.
2. **Authentication**: it computes a 16-byte **tag**, a cryptographic
   fingerprint of the ciphertext *and* of extra data you choose. Changing a
   single bit of either makes the tag check fail.

The nonce must **never** be reused with the same key: two messages encrypted
with the same key stream can be XORed together to cancel it, which leaks both
messages, and GCM's authentication breaks as well. `freqveil` draws a new
random salt (hence a new key) and a new random nonce for every encryption.

The "extra data" is the container header: Argon2id parameters, salt, nonce and
length are authenticated as **associated data** (AAD). Nobody can, for example,
lower the Argon2 cost written in a file without the decryption failing.

### One error message for two causes

A wrong password and a modified file both produce the same error: "wrong
password or corrupted data". This is on purpose. Telling them apart would give
an attacker an *oracle*, a way to learn something from each failed attempt.

### What the tests check

The code is tested with **known test vectors**: inputs whose correct output is
published (an Argon2id reference vector and a NIST AES-GCM vector). If the
library were wired incorrectly, the outputs would differ. Other tests check
the wrong password, every truncation of a valid container, modified headers,
and that random bytes never crash the parser (property-based tests with
`proptest`).

## 8. The whole pipeline, step by step

### `encode`: a 12-byte message in a 3-second stereo file

```text
"Meet at 10pm"                                    12 bytes
container: 56-byte header + 12 + 16-byte tag      84 bytes
frame:     16-byte header + 84 + 4-byte CRC       104 bytes = 832 bits
blocks:    ceil(832 / 63)                         14 blocks (13 full, the last uses 13 bits)
per channel: 14 / 2                               7 blocks = 448 frames ≈ 10 ms
```

1. **Check before working.** The password options are checked, the WAV is
   read and the capacity computed. The size of the data is checked **before**
   reading it, asking for the password or running Argon2: an oversized file
   fails in milliseconds.
2. **Check the destination.** The output must not be a directory, must not be
   the input file, and must not exist unless `--force` is given.
3. **Read the data and the password.** With `--password-prompt` the password is
   typed twice: a typo would make your data unrecoverable.
4. **Encrypt** into the container, then **frame** it.
5. **Embed.** Only the first 7 blocks of each channel are converted to
   floating point, transformed, modified by QIM, transformed back, rounded and
   clamped. Every other sample is copied unchanged, bit for bit. The work is
   proportional to the payload, not to the file: on a 5-minute file, `encode`
   takes about 0.8 s, mostly spent reading and writing the WAV.
6. **Verify.** The frame is extracted again from the integer samples. If it
   differs (clipping), nothing is written and you are told by how many
   decibels to lower the input.
7. **Write safely.** The WAV is written to a hidden temporary file next to the
   destination, then moved into place. Without `--force` the move uses a hard
   link, which fails if the destination appeared in the meantime; with
   `--force` it uses `rename`, which replaces the file in one step. Either
   way, a failure at any point leaves your existing files untouched.

### `decode`

1. Read the WAV and extract the 3 header blocks. No signature: "no freqveil
   payload found", and you are not even asked for a password.
2. Read the blocks announced by the length, check the CRC-32.
3. Ask for the password, run Argon2id with the stored parameters, decrypt and
   check the tag.
4. Write the data to a temporary file readable only by you (mode `0600` on
   Unix), then move it into place.

### Secrets in memory

The password, the derived key and your data are kept in buffers that are
overwritten with zeros when they are released (the `zeroize` crate). This
shortens the time a secret stays in memory; it cannot remove every copy (the
operating system may have swapped a page to disk, for example). See
`docs/SECURITY.md` for the exact list.

## 9. Measuring distortion

`freqveil compare` puts numbers on the difference between the cover `x` and
the stego file `y`:

- **MSE** (mean squared error): `mean((y − x)^2)`.
- **SNR** (signal-to-noise ratio): `10 × log10(sum x^2 / sum (y − x)^2)`, in
  decibels. Higher is better; +10 dB means ten times less error energy.
- **Level difference**: `20 × log10(RMS(y) / RMS(x))`, in decibels.
- **Maximum absolute error**: the largest change of a single sample.

On the 3-second stereo example with the 12-byte message, two runs measured an
MSE of 0.25 to 0.26, an SNR of about 80 dB and a maximum error of 30 to 34.
The values change slightly from run to run because the ciphertext, hence the
embedded bits, is different every time (random salt and nonce). With a
30,000-byte file instead of the message, the SNR dropped to about 55 dB.

Two lessons hide in these numbers:

1. **Averages can flatter.** Only 448 of the 132,300 frames were modified, but
   the MSE and the SNR average over the whole file. Locally, inside the
   modified 10 milliseconds, the distortion is much stronger. A longer message
   would lower the SNR.
2. **Coefficient changes add up.** Each coefficient moved by at most `Q = 16`,
   yet one sample moved by more than 30. A sample is a sum of 64 cosines; when several
   changes happen to point the same way, they add.

Finally, none of these metrics is a measure of what you **hear**. Hearing
depends on frequency, masking and context. `freqveil` has no perceptual
model, so it never claims that the result is inaudible.

## 10. Measuring robustness

### Bit error rate

Robustness asks: if someone processes the stego file (changes the volume,
compresses it...), does the payload survive? The **bit error rate** (BER) is
the fraction of embedded bits that come out wrong.

Because the payload is encrypted, its bits look random: about half are 0s and
half are 1s. An extractor that returns garbage therefore gets about half of
them right by luck. **A BER of 0.5 means "no information at all"**, not
"half recovered".

And because there is no error-correcting code, **one wrong bit is enough to
lose everything**: it breaks the CRC-32 or the GCM tag. A BER of 0.03 still
means "not recovered".

### What was measured

`cargo run --release --example robustness --features mp3` embeds a 15-byte
message (856 frame bits) in synthetic mono and stereo signals, applies each
transform, and decodes. A summary (full table in `docs/ALGORITHMS.md`):

| Transform | Result | Why |
| --- | --- | --- |
| Noise of ±1 | recovered | far below the tolerance of `Q/2 = 8` |
| Noise of ±5 | lost (BER ≈ 0.006) | a few coefficient errors exceed 8 |
| Cut the end | recovered | the payload sits at the start |
| Cut the start | lost (BER ≈ 0.4) | blocks no longer line up: no synchronisation |
| Volume ×0.5 or ×2 | lost | the grid is rescaled (section 4) |
| Resampling | lost | samples move, blocks no longer line up |
| Stereo to mono | lost (BER ≈ 0.43) | averaging L and R mixes two different payload halves |
| MP3 128 kbps, mono | lost (BER 0.03 to 0.05) | the codec's quantization noise exceeds `Q/2` here and there |

### The MP3 delay and cross-correlation

An MP3 encoder adds a delay: the decoded audio starts with a short stretch of
silence-like samples, then the signal (2,209 frames with the `rusty_mp3`
codec). Read as is, the blocks would be shifted and every bit would be garbage.
An early version of the laboratory did exactly that and reported a BER of
0.3992 for MP3: it measured the misalignment, not the codec.

The laboratory now finds the delay by **cross-correlation**: for every
candidate shift from 0 to 4,096 frames, it multiplies the original and the
decoded signal sample by sample and sums the products. The sum is largest when
the two line up. The decoded audio is then shifted back before extraction.

This is a **best case**: it uses the original signal, which a real receiver
does not have. `freqveil decode` does no such alignment.

### What it teaches

Fixed-step QIM on 64-sample blocks survives only tiny changes. Real robustness
would need synchronisation, error-correcting codes, a step that adapts to the
signal level, and coefficients chosen where codecs keep information. None of
this is implemented; the measurements show why it would be needed.

## 11. What freqveil does not protect

- **The presence of the payload.** The frame signature `FVTP` and the
  container header are embedded in the clear, in a fixed place. Anyone who
  knows `freqveil` can read the parity of the first coefficients and check for
  the signature; the CRC-32 then confirms it. Hiding that would require
  scrambling the bits and their positions with a key derived from the
  password, and would lose the friendly "no payload found" message given
  before the password is asked.
- **The length.** The length field reveals how much data is hidden.
- **Statistical analysis.** Even without the signature, QIM leaves traces (the
  coefficients cluster on a grid) that a steganalyst can look for.
- **A compromised computer.** A keylogger or an attacker reading memory sees
  everything.
- **The future.** Anyone who learns your password later can decrypt every file
  you encoded with it.

## 12. A tour of the code

| Concept | Where |
| --- | --- |
| WAV reading and writing, samples as `i32` | `src/audio.rs` |
| DCT and its inverse | `src/dsp/dct.rs` |
| Blocks and windows | `src/dsp/block.rs` |
| QIM embedding and extraction | `src/steganography/embedding.rs` |
| Bytes to bits | `src/steganography/bits.rs` |
| Frame version 2 | `src/steganography/frame.rs` |
| Argon2id and AES-256-GCM | `src/crypto.rs` |
| The whole chain: capacity, encode, decode | `src/pipeline.rs` |
| Distortion metrics | `src/analysis.rs` |
| Robustness and cross-correlation | `src/robustness.rs` |
| Command line, passwords, safe output | `src/cli.rs`, `src/output.rs` |

A good reading order: `pipeline::encode` (it calls everything else), then
`embedding.rs`, then `crypto.rs`. The tests next to each function show how it
is meant to be used.

## 13. Try it yourself

These experiments need Python 3 (for the test file) and a release build
(`cargo build --release`, binary in `target/release/freqveil`).

**1. Make a test file.** A 3-second stereo tone, 440 Hz on the left and 660 Hz
on the right:

```sh
python3 - <<'EOF'
import math, struct, wave
with wave.open("tone.wav", "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(44100)
    w.writeframes(b"".join(
        struct.pack("<hh",
                    int(8000 * math.sin(2 * math.pi * 440 * n / 44100)),
                    int(6000 * math.sin(2 * math.pi * 660 * n / 44100)))
        for n in range(3 * 44100)))
EOF
```

**2. Check the capacity.** `freqveil analyze -i tone.wav` should print
2,067 blocks per channel and 32,463 bytes of user data. Redo the computation
of section 5 by hand.

**3. Hide and measure.**

```sh
printf 'pw\n' | freqveil encode -i tone.wav -o stego.wav --message "Meet at 10pm" --password-stdin
freqveil compare --original tone.wav --modified stego.wav
```

Then hide a 30 KB file instead of the message and compare again. Explain why
the SNR drops (section 9).

**4. Wrong password.** `printf 'nope\n' | freqveil decode -i stego.wav -o out.txt --password-stdin`
fails with "wrong password or corrupted data". Why does it not say which one?
(section 7)

**5. Damage the file.** Flip one bit of one sample with Python, then decode
again:

```sh
python3 - <<'EOF'
data = bytearray(open("stego.wav", "rb").read())
frame = 300                       # inside the payload (the first 448 frames)
data[44 + frame * 4 + 1] ^= 0x40  # 44-byte header, 4 bytes per stereo frame, high byte of L
open("damaged.wav", "wb").write(data)
EOF
printf 'pw\n' | freqveil decode -i damaged.wav -o out.txt --password-stdin
```

The result is "frame checksum mismatch": the CRC-32 caught the damage. Now set
`frame = 5000` (outside the payload) and decode again: it succeeds, because
those samples carry no bits. With `frame = 50`, the damage hits the header and
the error becomes "no freqveil payload found".

**6. Robustness.** Run `cargo run --release --example robustness` twice. The
numbers change slightly between runs. Why? (Hint: section 7, the salt and the
nonce.)

**7. Going further.** Read `pipeline::encode` and find where the 448 frames of
section 8 are computed. Then think about how you would add an
error-correcting code, and what it would cost in capacity.

## 14. Glossary

| Term | Definition |
| --- | --- |
| AAD | Associated data: bytes authenticated by AES-GCM but not encrypted |
| AC coefficient | A DCT coefficient other than the first; it describes an oscillation |
| AES-256-GCM | Standard authenticated encryption with a 256-bit key |
| Argon2id | Memory-hard key derivation function, recommended for passwords |
| BER | Bit error rate: fraction of bits extracted wrongly |
| Bit depth | Number of bits per sample (8, 16, 24, 32) |
| Block | 64 consecutive samples of one channel, transformed together |
| Channel | One audio track (left or right in stereo) |
| Clipping | Cutting values that exceed full scale |
| Cover | The original audio file |
| CRC-32 | 32-bit checksum that detects accidental corruption |
| Cross-correlation | Sum of products of two signals at a given shift; peaks when they line up |
| DC coefficient | The first DCT coefficient, proportional to the block average |
| DCT | Discrete cosine transform: describes a block as a sum of cosines |
| Frame (audio) | One sample per channel at the same instant |
| Frame (format) | The `FVTP` structure that wraps the encrypted container |
| Full scale | The largest magnitude a sample can store |
| KDF | Key derivation function: turns a password into a key |
| MSB first | Bits of a byte taken from the most significant one |
| Nonce | Number used once per key in AES-GCM |
| Nyquist frequency | Half the sample rate: the highest frequency representable |
| Orthonormal | A transform that preserves lengths and energy (a rotation) |
| Payload | The data embedded in the cover |
| PCM | Raw, uncompressed samples |
| QIM | Quantization index modulation: a bit stored in the parity of a grid index |
| Salt | Random bytes mixed into key derivation, stored in the clear |
| Sample rate | Samples per second (44,100 for CD audio) |
| SNR | Signal-to-noise ratio, in decibels |
| Stego file | The cover with the payload inside |
| Steganalysis | Detecting hidden data |
| Tag | Authentication value checked by AES-GCM |
