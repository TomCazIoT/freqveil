# Reference files of the embedded format

Synthetic WAV files (generated sine waves, no private content) used by
`tests/format_compat.rs` to check that every version of the format stays
decodable.

| File | Version | Audio format | Message |
| --- | --- | --- | --- |
| `v1_mono16.wav` | 1 | mono, 16 bits, 4096 samples | `freqveil v1 fixture mono16` |
| `v1_stereo24.wav` | 1 | stereo, 24 bits, 4096 frames | `freqveil v1 fixture stereo24` |
| `v2_mono16.wav` | 2 | mono, 16 bits, 4096 samples | `freqveil v2 fixture mono16` |
| `v2_stereo24.wav` | 2 | stereo, 24 bits, 4096 frames | `freqveil v2 fixture stereo24` |

Test password: `fixture-password`.

Sources: `sin(0.1 n) × 1000` (mono 16 bits) and `sin(0.1 n) × 400000` on the
interleaved samples (stereo 24 bits), at 44.1 kHz. The v1 files were produced
by commit `993944c`, the v2 files by the commit that introduced format v2.
Never regenerate them: they must stay frozen.
