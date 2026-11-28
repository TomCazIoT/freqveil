---
title: "Algorithms: DCT, QIM and measured robustness"
description: "Exact conventions of the orthonormal DCT, QIM embedding parameters, distortion metrics and measured robustness of freqveil (noise, volume, resampling, MP3)."
---

# Algorithms

## Scope

This document gives the exact conventions, parameters and measurements of
what is implemented. For an introduction with intuition and worked examples,
read `docs/GUIDE.md` first.

- `freqveil::dsp`: orthonormal DCT, block transform with a rectangular or sine
  window, block FFT.
- `freqveil::steganography` and `freqveil::pipeline`: QIM embedding in DCT
  (or, through the API only, FFT) coefficients; format version 2.
- `freqveil::analysis`: comparison metrics.
- `freqveil::robustness` and `freqveil::mp3` (Cargo feature `mp3`): synthetic
  transforms and bit error rate.

No synchronisation search, error-correcting code or perceptual model is
implemented. The payload format and the capacity are described in
`docs/FORMAT.md`.

## Orthonormal DCT-II / DCT-III

For a block of `N` samples `x[n]`, `n = 0..N-1`, the orthonormal DCT-II is:

```text
X[0] = sqrt(1/N) * sum_{n=0}^{N-1} x[n]
X[k] = sqrt(2/N) * sum_{n=0}^{N-1} x[n] cos(pi (n + 1/2) k / N),  1 <= k < N
```

The inverse is the orthonormal DCT-III:

```text
x[n] = sqrt(1/N) X[0]
     + sqrt(2/N) * sum_{k=1}^{N-1} X[k] cos(pi (n + 1/2) k / N)
```

Properties:

- the pair is orthonormal and preserves energy:
  `sum_n x[n]^2 = sum_k X[k]^2`;
- reconstruction is exact up to floating-point error;
- no extra scale factor is left to the caller.

Implementation: `rustdct` 0.7.1 (MIT or Apache-2.0) computes the
non-normalised DCT-II and DCT-III in `O(N log N)`; the module applies the
factors above.

## Blocks, windows and overlap

Two configurations exist:

- `BlockDctConfig::rectangular(N)`: blocks of `N` samples, hop `H = N`,
  window `w[n] = 1`. Blocks do not overlap. This is what format v2 uses.
- `BlockDctConfig::sine_overlap(N)`: even `N`, hop `H = N/2`, window
  `w[n] = sin(pi (n + 1/2) / N)`. Blocks overlap by 50 %.

Analysis of block `b`:

1. form `x_b[n] = s[b H + n] * w[n]`, with zeros past the end of the signal;
2. apply the orthonormal DCT-II.

Synthesis:

1. apply the orthonormal DCT-III to the coefficients;
2. multiply by the same window `w[n]`;
3. overlap-add into the output;
4. divide each sample by the sum of `w[n]^2` of the blocks covering it.

The last step also normalises the edges, where only one block contributes;
without it the sine window would attenuate the start and the end. Edge samples
have a small `w[n]^2`, so the division slightly amplifies floating-point error.
The original length is stored in the spectrum and synthesis restores exactly
that length, including when it is not a multiple of `N`. The padding of the
last block is never written to the output.

No block size or profile is imposed by default: the configuration is explicit.

## Measured numerical errors

Measured with `cargo run --release --example dsp_error` on a synthetic signal
of 10,000 samples:

| Transform | Sizes measured | Maximum absolute error |
| --- | --- | ---: |
| DCT round trip | 2, 3, 4, 5, 8, 16, 32, 64, 128, 256, 1024 | 5.6e-17 to 5.6e-16 |
| Rectangular blocks | 16, 64, 256, 1024 | 4.4e-16 to 7.8e-16 |
| Sine blocks, 50 % | 16, 64, 256, 1024 | 5.0e-16 to 5.0e-14 |

These are measurements on a test set, not a universal guarantee. The
integration tests require `1e-10` for rectangular blocks and `1e-9` for sine
blocks.

## Quantization index modulation (QIM)

Format version 2 parameters (`freqveil::pipeline`):

- channels processed **separately**: each channel has its own blocks. Bits are
  distributed block by block, alternating between channels (block 0 L,
  block 0 R, block 1 L...), so the payload sits at the start of the file, in
  every channel;
- transform: rectangular block DCT, `N = 64`, hop `H = 64`;
- coefficients: all AC coefficients (`1..64`) of each block. The DC
  coefficient (`0`) is excluded so that the block mean does not drift;
- step **relative to full scale**: `Q = max(16, 2^(bits-1-11))`, that is
  `Q = 16` for 8 and 16 bits, `4096` for 24 bits and `2^20` for 32 bits. The
  relative distortion is the same as in 16 bits whatever the depth. The floor
  of 16 is the smallest step that survives integer rounding (see below), which
  makes the embedding very audible in 8 bits;
- one bit per AC coefficient, so 63 bits per **complete** block. A final
  partial block is never used: synthesis would only write its first samples,
  and re-analysis pads it with zeros, which gives different coefficients.

Embedding bit `b` in coefficient `c`:

```text
q = round(c / Q)
if (q mod 2) != b:
    if c / Q >= q: q = q + 1   (neighbour on the side of the residual)
    else:          q = q - 1
c' = q * Q
```

Choosing the neighbour on the side of the residual bounds the change by `Q`
(instead of `1.5 Q` with a systematic `q + 1`) and removes the upward bias.
Extraction only reads the parity, so both neighbours decode the same way: the
choice is compatible with files written before it.

Extraction:

```text
q = round(c' / Q)
b = q mod 2
```

**Why the bits survive integer PCM.** After the inverse DCT, each sample is
rounded to an integer: the rounding error `e[n]` satisfies `|e[n]| <= 1/2`.
The error on a coefficient is `sum_n e[n] * phi_k[n]`, where `phi_k` is a basis
vector of unit norm. By Cauchy-Schwarz,
`|sum_n e[n] phi_k[n]| <= (1/2) * sum_n |phi_k[n]| <= (1/2) * sqrt(N) = 4`
for `N = 64`. Extraction is correct as long as the error stays below
`Q / 2 = 8`, so the bound holds with a margin of 2 **provided no sample is
clipped**. A signal close to full scale may be clipped after embedding. To
avoid relying on this hypothesis, `encode` re-extracts the payload from the
integer samples before writing the file; on failure it writes nothing and
reports the level reduction to apply.

Extraction assumes that embedding starts at the first sample and that the same
block configuration is used. No synchronisation search is implemented.

Format version 1, still read by `decode`, worked on the **interleaved** L/R
stream with a fixed `Q = 16`. A stereo block then mixed 32 frames of both
channels, which is meaningless for a frequency transform. Format version 2
fixes this.

Measured consequence (test `version_2_survives_24_to_16_bit_conversion`): with
a relative step, converting a version 2 file from 24 to 16 bits (division by
256 and rounding) divides the coefficients by 256. The step becomes exactly
`Q = 16`, the one a 16-bit decoder expects, and the rounding error (at most 4)
stays below `Q/2`, so the payload is recovered. With format version 1
(`Q = 16` in 24 bits), this conversion destroyed the payload.

## Quality metrics

`compare` computes, on the common prefix of two PCM signals of the same
format:

- `MSE = (1/N) * sum_{i=0}^{N-1} (y[i] - x[i])^2`;
- `SNR = 10 * log10(sum x[i]^2 / sum (y[i] - x[i])^2)` in dB;
- level difference `= 20 * log10(RMS(y) / RMS(x))` in dB;
- maximum absolute error.

These metrics measure sample error. They do not represent perceived quality,
and they average over the whole file: since only the first blocks carry bits,
a short message gives a high SNR even though the modified blocks are locally
much more distorted. An infinite SNR is printed when the error is zero.

## Block Fourier transform (experimental)

An experimental method uses a complex FFT on non-overlapping rectangular
blocks. The independent coefficients of a real signal are bins `1..=N/2`.
Embedding changes the real part of each selected bin and of its conjugate,
with the same step `Q = 16` and the same QIM rule; the imaginary part is kept
to preserve conjugate symmetry. Only complete blocks are used. The test
payload uses algorithm id `1` (`BlockFft`). The capacity is `N/2` bits per
block, 32 bits for `N = 64`, against 63 for the DCT. Reconstruction takes the
real part of the inverse FFT divided by `N`.

This method is only reachable through the API, not through the CLI, and has
not been evaluated for robustness or perceived quality.

## MP3

`freqveil::mp3` (Cargo feature `mp3`, disabled by default) uses `rusty_mp3`
1.2.2 to encode and decode MP3 (MPEG-1/2/2.5 Layer III). Integer PCM samples
are converted to `f32` in `[-1, 1]`, encoded in CBR, decoded back to `f32` and
converted to integer PCM.

MP3 changes the signal and its length: the decoder first outputs the encoder
delay, then the signal, padded to a whole number of MP3 frames. Decoding may
overshoot full scale; such samples are clipped and counted. The laboratory
compensates the delay by cross-correlation (see below). With `rusty_mp3`
1.2.2, the measured delay is **2209 frames** at 128 and 64 kbps, stable across
runs.

## Measured robustness

`freqveil::robustness` measures the real version 2 chain (`pipeline::encode`):
encrypted container, version 2 frame, per-channel QIM. For each transform it
reports:

- the bit error rate (BER) on the frame bits (header included), read back by
  `pipeline::extract_v2_bits`;
- recovery: whether `pipeline::decode` returns exactly the original data;
- the number of clipped samples and, for MP3, the compensated delay.

A transform that fails is reported as an error with a BER of "n/a": no default
value is invented.

**Delay compensation.** The delay is the lag in `0..=4096` frames that
maximises the cross-correlation of the first channel over at most 16,384
frames. The output is then cut to the original length. This uses the
reference signal, which a real receiver does not have, so the MP3 results are
a **best case**. `freqveil decode` compensates no delay.

Measured with `cargo run --release --example robustness --features mp3` on two
synthetic signals of 8192 frames, 16 bits, 48 kHz (`Q = 16`): one mono, one
stereo whose channels differ (distinct frequencies, phases and levels).
Payload: 15 bytes, that is 856 frame bits. The salt and nonce are random, so
the frame bits change on every run: the table gives the range observed over 5
runs. No sample was clipped.

| Transform | BER mono | Recovered (mono) | BER stereo | Recovered (stereo) |
| --- | ---: | --- | ---: | --- |
| Volume ×0.5 | 0.27 to 0.30 | no | 0.27 to 0.29 | no |
| Volume ×2.0 | 0.33 to 0.35 | no | 0.34 to 0.36 | no |
| Additive noise, amplitude 1 | 0 | yes (5/5) | 0 | yes (5/5) |
| Additive noise, amplitude 5 | 0.005 to 0.008 | no | 0.005 to 0.006 | no |
| Requantization to 12 bits | 0.067 to 0.079 | no | 0.074 to 0.095 | no |
| Requantization to 8 bits | 0.48 to 0.51 | no | 0.47 to 0.52 | no |
| Truncation to 4096 samples | 0 | yes (5/5) | 0 | yes (5/5) |
| Crop 1024..5120 | 0.41 to 0.43 | no | 0.38 to 0.41 | no |
| Resampling ×0.5 | 0.45 to 0.50 | no | 0.43 to 0.49 | no |
| Resampling ×2.0 | 0.44 to 0.46 | no | 0.43 to 0.48 | no |
| Conversion to mono | 0 (no-op) | yes (5/5) | 0.42 to 0.44 | no |
| Conversion to stereo | 0.35 to 0.39 | no | 0 (no-op) | yes (5/5) |
| MP3 128 kbps, delay compensated | 0.030 to 0.054 | no | 0.35 to 0.39 | no |
| MP3 64 kbps, delay compensated | 0.23 to 0.30 | no | 0.41 to 0.44 | no |

How to read it:

- The frame carries ciphertext, so its bits are close to uniformly random: a
  BER near 0.5 is chance, not partial recovery.
- Without an error-correcting code, a single wrong bit breaks the CRC-32 or
  the GCM tag. A low but non-zero BER (noise of amplitude 5, MP3 128 kbps in
  mono) therefore means "not recovered".
- The former MP3 value of 0.3992 came from an uncompensated delay: the
  decoder read the encoder delay and returned all-zero bits. It did not
  measure the codec.
- The stereo-to-mono conversion is measured on a real stereo signal: mixing
  the channels destroys the QIM parity (BER near chance). Format version 2
  processes channels separately and does not survive a down-mix.
- Stereo MP3 is much more destructive than mono MP3 at the same bitrate; the
  cause (joint stereo, bit allocation) has not been analysed.
- `ResampleNearest` is nearest-neighbour resampling without filtering, not a
  realistic resampler.

These results show that fixed-step QIM is not scale invariant and does not
survive resampling, cropping, channel mixing or MP3. It survives very small
noise and truncation when the payload fits in the kept prefix. They are
measurements on a test set, not a promise.

## Measured performance

The pipeline only transforms the useful blocks. `encode` analyses and
resynthesises the first `ceil(bits / 63)` blocks, spread over the channels,
and copies the other samples unchanged; tests check that those samples are
bit-identical. `decode` first reads the header blocks (16 bytes, 3 blocks),
then only the blocks of the announced frame. The cost therefore depends on the
payload size, not on the file length.

End-to-end CLI measurements on a 5-minute stereo 16-bit WAV at 44.1 kHz
(50 MiB, 26.5 M samples) with a 15-byte message, release build. The peak RSS
is measured with `wait4`, over 3 runs:

| Command | Before (lot B commit) | After | Peak RSS before | Peak RSS after |
| --- | ---: | ---: | ---: | ---: |
| `encode` | 3.0 to 3.3 s | 0.77 to 0.89 s | 1,140 MiB | 206 MiB |
| `decode` | 1.0 to 1.3 s | 0.50 to 0.58 s | 432 MiB | 124 MiB |
| `analyze` | 0.48 s | 0.49 s | 104 MiB | 104 MiB |

`cargo run --release --example pipeline_bench` measures the pipeline alone on
the same signal in memory: `encode` about 93 ms, of which about 36 ms is
Argon2id; extraction without password about 24 µs; decryption about 36 ms. The
rest of the CLI time is WAV reading and writing (`hound`, about 0.5 s for
50 MiB), now the dominant cost. These values depend on the machine: they are
measurements, not guarantees.

## Limitations

- The DCT is applied to each block independently; it is not an MDCT.
- The coefficient selection is fixed (all AC) and not optimised for perceived
  quality.
- Fixed-step QIM is not scale invariant, nor robust to resampling or cropping.
- The experimental FFT has a lower capacity and has not been evaluated for
  robustness.
- MP3 compression was tested with `rusty_mp3`, delay compensated: the payload
  is not recovered with the current fixed-step QIM, even at 128 kbps in mono
  where the BER drops to about 4 %.
- The stereo-to-mono conversion destroys the version 2 payload.
- No `quality`, `balanced` or `robust` profile with measured behaviour exists
  yet.
