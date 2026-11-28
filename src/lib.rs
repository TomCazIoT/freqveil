//! Audio steganography laboratory: hide encrypted data in WAV PCM audio.
//!
//! `freqveil` encrypts data with AES-256-GCM (key derived from a password by
//! Argon2id), then embeds it by quantization index modulation (QIM) in the AC
//! coefficients of an orthonormal DCT computed on 64-sample blocks of each
//! channel. The same crate builds the `freqveil` command-line tool.
//!
//! # Example
//!
//! Hide a message in a synthetic mono signal, then read it back:
//!
//! ```
//! use freqveil::audio::PcmAudio;
//! use freqveil::pipeline;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let samples: Vec<f64> = (0..8192).map(|n| 1000.0 * (0.05 * n as f64).sin()).collect();
//! let cover = PcmAudio::from_f64_samples(1, 48_000, 16, &samples)?;
//!
//! let capacity = pipeline::capacity(&cover)?;
//! assert!(capacity.max_user_bytes >= 12);
//!
//! let encoded = pipeline::encode(&cover, b"Meet at 10pm", b"correct horse")?;
//! let message = pipeline::decode(&encoded.audio, b"correct horse")?;
//! assert_eq!(message, b"Meet at 10pm");
//!
//! // A wrong password fails without revealing anything.
//! assert!(pipeline::decode(&encoded.audio, b"wrong").is_err());
//! # Ok(())
//! # }
//! ```
//!
//! Use [`audio::PcmAudio::read_wav`] and [`audio::PcmAudio::write_wav`] to
//! work with files.
//!
//! # Modules
//!
//! | Module | Role |
//! | --- | --- |
//! | [`pipeline`] | Complete format version 2 chain: capacity, encode, decode |
//! | [`audio`] | WAV PCM reading and writing, samples kept as integers |
//! | [`dsp`] | Orthonormal DCT, block transforms, block FFT |
//! | [`steganography`] | Bit packing, frames, QIM embedding and extraction |
//! | [`crypto`] | Encrypted container: Argon2id and AES-256-GCM |
//! | [`analysis`] | Distortion metrics (MSE, SNR, level, maximum error) |
//! | [`robustness`] | Audio transforms and bit error rate measurement |
//! | `mp3` | MP3 round trip for robustness tests (Cargo feature `mp3`) |
//!
//! # Limits
//!
//! The presence of a payload is detectable by anyone who knows `freqveil`
//! (the frame signature is in the clear); only the content is protected. The
//! payload does not survive volume changes, resampling, cropping the start of
//! the file, a stereo-to-mono down-mix or MP3 compression (measured). See the
//! [guide](https://tomcaziot.github.io/freqveil/GUIDE.html) for a detailed
//! explanation and the
//! [repository](https://github.com/TomCazIoT/freqveil) for the measurements.

pub mod analysis;
pub mod audio;
pub mod crypto;
pub mod dsp;
#[cfg(feature = "mp3")]
pub mod mp3;
pub mod pipeline;
pub mod robustness;
pub mod steganography;
