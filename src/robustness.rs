//! Robustness laboratory: applies audio transforms to a stego signal and
//! measures what survives.
//!
//! The measurement uses the real format version 2 chain ([`pipeline`]):
//! encryption, frame, per-channel QIM. For each transform it reports the bit
//! error rate (BER) on the embedded frame bits and whether the user data is
//! recovered by [`pipeline::decode`]. Because the frame carries ciphertext,
//! its bits are close to uniformly random: a BER near 0.5 means the bits are
//! no better than chance.
//!
//! Every failure is reported explicitly; no error is turned into a default
//! value.

use thiserror::Error;

use crate::audio::{AudioError, PcmAudio};
#[cfg(feature = "mp3")]
use crate::mp3;
use crate::pipeline::{self, PipelineError};

#[derive(Clone, Debug)]
pub enum Transform {
    Volume(f64),
    AddNoise {
        amplitude: f64,
        seed: u64,
    },
    QuantizeBits(u8),
    Truncate(usize),
    Crop {
        start: usize,
        end: usize,
    },
    ResampleNearest(f64),
    ToMono,
    ToStereo,
    /// MP3 encode/decode round trip (crate feature `mp3`).
    #[cfg(feature = "mp3")]
    Mp3 {
        bitrate_kbps: u32,
    },
}

/// Error raised when a transform cannot be applied.
#[derive(Debug, Error)]
pub enum TransformError {
    #[error("invalid quantization depth {0}: expected 1 to 32 bits")]
    InvalidDepth(u8),
    #[error("empty crop range")]
    EmptyCrop,
    #[error("invalid resampling factor {0}")]
    InvalidResampleFactor(f64),
    #[error("resampling produces an invalid sample rate")]
    InvalidSampleRate,
    #[error("unsupported channel count {0}")]
    UnsupportedChannels(u16),
    #[error("signal too short to estimate the delay")]
    AlignmentTooShort,
    #[error("transformed audio is not valid PCM: {0}")]
    Audio(#[from] AudioError),
    #[cfg(feature = "mp3")]
    #[error(transparent)]
    Mp3(#[from] mp3::Mp3CodecError),
}

/// Largest MP3 delay searched by [`align_to_reference`], in frames. Encoder
/// delays are around one or two MP3 granules (576 to 2304 frames).
#[cfg(feature = "mp3")]
pub const MAX_MP3_DELAY_FRAMES: usize = 4096;
/// Frames correlated by [`align_to_reference`] for each candidate delay.
const ALIGNMENT_WINDOW_FRAMES: usize = 16_384;

/// Audio produced by a transform.
#[derive(Clone, Debug)]
pub struct TransformOutput {
    /// Transformed audio.
    pub audio: PcmAudio,
    /// Samples saturated to the PCM range by the transform.
    pub clipped: usize,
    /// Delay removed by alignment, in frames (MP3 only).
    pub delay_frames: Option<usize>,
}

/// Measurement for one transform.
#[derive(Clone, Debug)]
pub struct RobustnessResult {
    /// `Debug` form of the transform.
    pub transform: String,
    /// Interleaved samples before the transform.
    pub input_samples: usize,
    /// Interleaved samples after the transform (0 if it failed).
    pub output_samples: usize,
    /// Samples clipped by the transform.
    pub clipped_samples: usize,
    /// Delay compensated before extraction, in frames.
    pub delay_frames: Option<usize>,
    /// Frame bits embedded in the stego signal.
    pub embedded_bits: usize,
    /// Bits that could be read back (fewer when the signal got shorter).
    pub compared_bits: usize,
    /// Bits that differ from the embedded ones.
    pub bit_errors: usize,
    /// `bit_errors / compared_bits`, or `None` when no bit was compared.
    pub ber: Option<f64>,
    /// Whether [`pipeline::decode`] returned the original data.
    pub payload_recovered: bool,
    /// Why the transform or the bit extraction failed, if it did.
    pub error: Option<String>,
    /// Why decoding failed, if it did.
    pub decode_error: Option<String>,
}

/// Error that prevents the whole measurement.
#[derive(Debug, Error)]
pub enum RobustnessError {
    #[error("cannot build the stego signal: {0}")]
    Encode(#[source] PipelineError),
    #[error("cannot read back the embedded bits: {0}")]
    Reference(#[source] PipelineError),
}

/// Applies `transform` to `audio`.
///
/// Output samples are rounded and saturated to the PCM range; the number of
/// clipped samples is reported.
pub fn apply_transform(
    transform: &Transform,
    audio: &PcmAudio,
) -> Result<TransformOutput, TransformError> {
    let channels = audio.channels();
    let sample_rate = audio.sample_rate();
    let bits = audio.bits_per_sample();
    let samples = audio.to_f64_samples();

    let (output_samples, out_channels, out_rate, out_bits) = match transform {
        Transform::Volume(gain) => {
            let out = samples.iter().map(|sample| sample * gain).collect();
            (out, channels, sample_rate, bits)
        }
        Transform::AddNoise { amplitude, seed } => {
            let mut state = *seed;
            let mut out = Vec::with_capacity(samples.len());
            for sample in &samples {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let noise = ((state >> 32) as f64 / u32::MAX as f64 - 0.5) * 2.0 * amplitude;
                out.push(sample + noise);
            }
            (out, channels, sample_rate, bits)
        }
        Transform::QuantizeBits(depth) => {
            if *depth == 0 || *depth > 32 {
                return Err(TransformError::InvalidDepth(*depth));
            }
            let levels = (1_i64 << depth) as f64;
            let scale = ((1_i64 << (bits - 1)) as f64) / (levels / 2.0);
            let out = samples
                .iter()
                .map(|sample| (sample / scale).round() * scale)
                .collect();
            (out, channels, sample_rate, bits)
        }
        Transform::Truncate(length) => {
            let channels = usize::from(channels);
            let frame_length = length / channels * channels;
            let end = frame_length.min(samples.len());
            (samples[..end].to_vec(), audio.channels(), sample_rate, bits)
        }
        Transform::Crop { start, end } => {
            let channels = usize::from(channels);
            let start = (start / channels) * channels;
            let end = (end / channels) * channels;
            let end = end.min(samples.len());
            if start >= end {
                return Err(TransformError::EmptyCrop);
            }
            (
                samples[start..end].to_vec(),
                audio.channels(),
                sample_rate,
                bits,
            )
        }
        Transform::ResampleNearest(factor) => {
            if *factor <= 0.0 {
                return Err(TransformError::InvalidResampleFactor(*factor));
            }
            let new_rate = (sample_rate as f64 * factor).round() as u32;
            if new_rate == 0 {
                return Err(TransformError::InvalidSampleRate);
            }
            let new_frames = (samples.len() as f64 / channels as f64 * factor).round() as usize;
            let mut out = Vec::with_capacity(new_frames * usize::from(channels));
            for frame in 0..new_frames {
                let source_frame = (frame as f64 / factor).round() as usize;
                let source_index = source_frame * usize::from(channels);
                for channel in 0..usize::from(channels) {
                    let index = source_index + channel;
                    if index < samples.len() {
                        out.push(samples[index]);
                    } else {
                        out.push(0.0);
                    }
                }
            }
            (out, channels, new_rate, bits)
        }
        Transform::ToMono => {
            if channels == 1 {
                (samples.to_vec(), 1, sample_rate, bits)
            } else if channels == 2 {
                let mut out = Vec::with_capacity(samples.len() / 2);
                for frame in samples.as_chunks::<2>().0 {
                    out.push((frame[0] + frame[1]) * 0.5);
                }
                (out, 1, sample_rate, bits)
            } else {
                return Err(TransformError::UnsupportedChannels(channels));
            }
        }
        #[cfg(feature = "mp3")]
        Transform::Mp3 { bitrate_kbps } => {
            let (decoded, clipped) = mp3::mp3_roundtrip(audio, *bitrate_kbps)?;
            let (aligned, delay) = align_to_reference(audio, &decoded, MAX_MP3_DELAY_FRAMES)?;
            return Ok(TransformOutput {
                audio: aligned,
                clipped,
                delay_frames: Some(delay),
            });
        }
        Transform::ToStereo => {
            if channels == 2 {
                (samples.to_vec(), 2, sample_rate, bits)
            } else if channels == 1 {
                let mut out = Vec::with_capacity(samples.len() * 2);
                for sample in &samples {
                    out.push(*sample);
                    out.push(*sample);
                }
                (out, 2, sample_rate, bits)
            } else {
                return Err(TransformError::UnsupportedChannels(channels));
            }
        }
    };

    let (audio, clipped) =
        PcmAudio::from_f64_samples_saturating(out_channels, out_rate, out_bits, &output_samples)?;
    Ok(TransformOutput {
        audio,
        clipped,
        delay_frames: None,
    })
}

/// Estimates the delay of `delayed` relative to `reference` and removes it.
///
/// The delay is the lag in `0..=max_lag` frames that maximises the
/// cross-correlation of the first channel over a fixed window. This uses the
/// reference signal, which a real receiver does not have: results obtained
/// after alignment are a best case. The output is cut to the reference length
/// when it is longer.
pub fn align_to_reference(
    reference: &PcmAudio,
    delayed: &PcmAudio,
    max_lag: usize,
) -> Result<(PcmAudio, usize), TransformError> {
    if delayed.channels() != reference.channels() {
        return Err(TransformError::UnsupportedChannels(delayed.channels()));
    }
    let channels = usize::from(reference.channels());
    let reference_first: Vec<f64> = first_channel(reference);
    let delayed_first: Vec<f64> = first_channel(delayed);
    let window = reference_first
        .len()
        .min(delayed_first.len().saturating_sub(max_lag))
        .min(ALIGNMENT_WINDOW_FRAMES);
    if window == 0 {
        return Err(TransformError::AlignmentTooShort);
    }

    let mut best_lag = 0usize;
    let mut best_score = f64::NEG_INFINITY;
    for lag in 0..=max_lag {
        let score: f64 = reference_first[..window]
            .iter()
            .zip(&delayed_first[lag..lag + window])
            .map(|(left, right)| left * right)
            .sum();
        if score > best_score {
            best_score = score;
            best_lag = lag;
        }
    }

    let start = best_lag * channels;
    let end = delayed
        .samples()
        .len()
        .min(start + reference.samples().len());
    let aligned = PcmAudio::new(
        delayed.channels(),
        delayed.sample_rate(),
        delayed.bits_per_sample(),
        delayed.samples()[start..end].to_vec(),
    )?;
    Ok((aligned, best_lag))
}

fn first_channel(audio: &PcmAudio) -> Vec<f64> {
    audio
        .samples()
        .iter()
        .step_by(usize::from(audio.channels()))
        .map(|sample| f64::from(*sample))
        .collect()
}

/// Encodes `data` with the format version 2 pipeline, applies each transform
/// and measures the bit errors and the recovery of `data`.
///
/// Decoding runs Argon2 once per transform.
pub fn measure_pipeline(
    audio: &PcmAudio,
    data: &[u8],
    password: &[u8],
    transforms: &[Transform],
) -> Result<Vec<RobustnessResult>, RobustnessError> {
    let encoded = pipeline::encode(audio, data, password).map_err(RobustnessError::Encode)?;
    let stego = encoded.audio;
    let embedded_bits = encoded.embedded_bits;
    let reference =
        pipeline::extract_v2_bits(&stego, embedded_bits).map_err(RobustnessError::Reference)?;

    Ok(transforms
        .iter()
        .map(|transform| measure_one(transform, &stego, &reference, data, password))
        .collect())
}

fn measure_one(
    transform: &Transform,
    stego: &PcmAudio,
    reference: &[u8],
    data: &[u8],
    password: &[u8],
) -> RobustnessResult {
    let mut result = RobustnessResult {
        transform: format!("{transform:?}"),
        input_samples: stego.samples().len(),
        output_samples: 0,
        clipped_samples: 0,
        delay_frames: None,
        embedded_bits: reference.len(),
        compared_bits: 0,
        bit_errors: 0,
        ber: None,
        payload_recovered: false,
        error: None,
        decode_error: None,
    };

    let output = match apply_transform(transform, stego) {
        Ok(output) => output,
        Err(error) => {
            result.error = Some(error.to_string());
            return result;
        }
    };
    result.output_samples = output.audio.samples().len();
    result.clipped_samples = output.clipped;
    result.delay_frames = output.delay_frames;

    match pipeline::extract_v2_bits(&output.audio, reference.len()) {
        Ok(bits) => {
            result.compared_bits = bits.len();
            result.bit_errors = bits
                .iter()
                .zip(reference)
                .filter(|(left, right)| left != right)
                .count();
            if !bits.is_empty() {
                result.ber = Some(result.bit_errors as f64 / bits.len() as f64);
            }
        }
        Err(error) => result.error = Some(error.to_string()),
    }

    match pipeline::decode(&output.audio, password) {
        Ok(decoded) => {
            result.payload_recovered = decoded == data;
            if !result.payload_recovered {
                result.decode_error = Some("decoded data differs from the original".to_string());
            }
        }
        Err(error) => result.decode_error = Some(error.to_string()),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &[u8] = b"robustness-test-password";
    const DATA: &[u8] = b"robustness";

    /// Stereo signal whose channels differ, so a down-mix changes both.
    fn stereo(frames: usize) -> PcmAudio {
        let mut samples = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let n = n as f64;
            samples.push(1000.0 * (0.071 * n).sin() + 250.0 * (0.193 * n).cos());
            samples.push(800.0 * (0.053 * n + 1.0).sin() + 300.0 * (0.231 * n).cos());
        }
        PcmAudio::from_f64_samples(2, 48_000, 16, &samples).expect("valid audio")
    }

    #[test]
    fn alignment_finds_a_known_delay() {
        let reference = stereo(8192);
        let delay = 1234;
        let mut delayed = vec![0; delay * 2];
        delayed.extend_from_slice(reference.samples());
        delayed.extend(std::iter::repeat_n(0, 600));
        let delayed = PcmAudio::new(2, 48_000, 16, delayed).expect("valid audio");

        let (aligned, found) = align_to_reference(&reference, &delayed, 4096).expect("aligned");
        assert_eq!(found, delay);
        assert_eq!(aligned, reference);
    }

    #[test]
    fn alignment_rejects_a_signal_shorter_than_the_search() {
        let reference = stereo(1024);
        assert!(matches!(
            align_to_reference(&reference, &reference, 4096),
            Err(TransformError::AlignmentTooShort)
        ));
    }

    #[test]
    fn lossless_transforms_recover_and_stereo_down_mix_does_not() {
        let audio = stereo(4096);
        let results = measure_pipeline(
            &audio,
            DATA,
            PASSWORD,
            &[
                Transform::ToStereo,
                Transform::Truncate(6000),
                Transform::ToMono,
            ],
        )
        .expect("measurement runs");

        for result in &results[..2] {
            assert_eq!(result.ber, Some(0.0), "{result:?}");
            assert!(result.payload_recovered, "{result:?}");
            assert_eq!(result.compared_bits, result.embedded_bits);
        }

        // The down-mix averages two different channels: the parity of the
        // QIM lattice is lost and the BER is close to chance.
        let mono = &results[2];
        assert_eq!(mono.output_samples, 4096);
        assert!(!mono.payload_recovered, "{mono:?}");
        let ber = mono.ber.expect("bits were compared");
        assert!(ber > 0.3, "{mono:?}");
        assert!(mono.decode_error.is_some());
    }

    #[test]
    fn failed_transform_is_reported_without_an_invented_ber() {
        let results =
            measure_pipeline(&stereo(4096), DATA, PASSWORD, &[Transform::QuantizeBits(0)])
                .expect("measurement runs");
        let result = &results[0];
        assert_eq!(result.ber, None);
        assert_eq!(result.compared_bits, 0);
        assert!(!result.payload_recovered);
        assert!(result
            .error
            .as_deref()
            .is_some_and(|error| error.contains("quantization depth")));
    }

    #[test]
    fn encode_failure_is_propagated() {
        let tiny = stereo(64);
        assert!(matches!(
            measure_pipeline(&tiny, DATA, PASSWORD, &[Transform::ToMono]),
            Err(RobustnessError::Encode(_))
        ));
    }

    #[test]
    fn transforms_saturate_and_count_clipping() {
        let audio = PcmAudio::new(1, 48_000, 16, vec![20_000, -20_000, 100]).expect("valid");
        let output = apply_transform(&Transform::Volume(2.0), &audio).expect("applied");
        assert_eq!(output.audio.samples(), &[32_767, -32_768, 200]);
        assert_eq!(output.clipped, 2);
    }

    /// Without delay compensation the MP3 BER was a constant 0.3992: the
    /// decoder read the encoder delay instead of the payload.
    #[cfg(feature = "mp3")]
    #[test]
    fn mp3_delay_is_compensated() {
        let samples: Vec<f64> = (0..8192)
            .map(|n| {
                let n = n as f64;
                1000.0 * (0.071 * n).sin() + 250.0 * (0.193 * n).cos()
            })
            .collect();
        let audio = PcmAudio::from_f64_samples(1, 48_000, 16, &samples).expect("valid audio");
        let results = measure_pipeline(
            &audio,
            DATA,
            PASSWORD,
            &[Transform::Mp3 { bitrate_kbps: 128 }],
        )
        .expect("measurement runs");
        let result = &results[0];
        assert!(
            result.delay_frames.is_some_and(|delay| delay > 0),
            "{result:?}"
        );
        assert_eq!(result.output_samples, audio.samples().len());
        let ber = result.ber.expect("bits were compared");
        assert!(ber < 0.2, "{result:?}");
    }
}
