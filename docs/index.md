---
title: "freqveil: audio steganography in Rust"
description: "Hide an encrypted message or file in a WAV audio file. Open-source Rust tool: AES-256-GCM, Argon2id, QIM in DCT coefficients, measured robustness."
permalink: /
---

# Hide encrypted data in WAV audio files

**freqveil** is an open-source command-line tool and Rust library for **audio
steganography**. It hides a text or any file inside a **WAV** recording,
protected by a password: the data is encrypted with **AES-256-GCM** (key
derived by **Argon2id**), then embedded by **quantization index modulation**
in the **DCT coefficients** of the sound. It also tells you exactly how much a
file can hold, and measures the distortion and the robustness of the result.

It is a laboratory for learning and research. It keeps the content secret,
but it does not hide the fact that a file carries data from someone who knows
the tool.

[Source code on GitHub](https://github.com/TomCazIoT/freqveil) ·
[API documentation](https://docs.rs/freqveil) ·
[crates.io](https://crates.io/crates/freqveil)

## What it does

- Hides text, standard input or a binary file in WAV PCM audio: mono or
  stereo, 8 to 32 bits, any sample rate.
- Encrypts and authenticates the data before hiding it; a wrong password and a
  modified file give the same error, never partial data.
- Reports the exact capacity: about 10.6 KiB per second of CD-quality stereo.
- Verifies the hidden data before writing, and never destroys an existing
  file.
- Measures distortion (MSE, SNR) and robustness (bit error rate after noise,
  volume change, resampling, cropping, mono down-mix, MP3).

## Try it in one minute

```sh
cargo install --git https://github.com/TomCazIoT/freqveil
freqveil analyze -i music.wav
printf 'Meet at 10pm' | freqveil encode -i music.wav -o secret.wav \
  --message-stdin --password-prompt
freqveil decode -i secret.wav -o message.txt --password-prompt
```

## Learn how it works

- [The student guide](GUIDE.md): digital audio, the DCT, QIM, the format and
  the cryptography explained from scratch, with worked numbers and exercises.
- [Algorithms and measurements](ALGORITHMS.md): exact conventions, parameters
  and the measured robustness table.
- [Embedded format](FORMAT.md): every byte of what is hidden in the sound.
- [Security](SECURITY.md): threat model, cryptography and limits.
- [Architecture](ARCHITECTURE.md): modules and data flow of the Rust code.
- [Audit report](AUDIT.md): the code review that shaped the current version.

## Common questions

**Is the hidden message encrypted?** Yes, with AES-256-GCM and a key derived
from your password by Argon2id, before anything is embedded.

**Does it survive MP3 compression?** No. This was measured: MP3, volume
changes, resampling and cropping the start all erase the payload. Very small
noise and cutting the end are survived.

**Can someone detect the hidden data?** Yes, if they know freqveil: the frame
signature is in the clear. The content stays confidential.

**Why WAV?** Hiding bits in frequency coefficients needs exact samples. WAV
PCM is lossless; lossy formats change the samples.

## License

MIT for the code. The test recordings in the repository are under Creative
Commons licences (CC0 and CC BY 3.0).
