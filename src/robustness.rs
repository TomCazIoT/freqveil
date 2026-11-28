use thiserror::Error;

use crate::audio::{AudioError, PcmAudio};
use crate::dsp::BlockDctConfig;
#[cfg(feature = "mp3")]
use crate::mp3;
use crate::steganography::bytes_to_bits;
use crate::steganography::{embed, extract, extract_bits, TestPayload};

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
    #[error("transformed audio is not valid PCM: {0}")]
    Audio(#[from] AudioError),
    #[cfg(feature = "mp3")]
    #[error(transparent)]
    Mp3(#[from] mp3::Mp3CodecError),
}

#[derive(Clone, Debug)]
pub struct RobustnessResult {
    pub transform: String,
    pub input_samples: usize,
    pub output_samples: usize,
    pub compared_bits: usize,
    pub bit_errors: usize,
    pub ber: f64,
    pub payload_recovered: bool,
    pub error: Option<String>,
}

pub fn apply_transform(
    transform: &Transform,
    audio: &PcmAudio,
) -> Result<PcmAudio, TransformError> {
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
            return Ok(mp3::mp3_roundtrip(audio, *bitrate_kbps)?);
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

    Ok(PcmAudio::from_f64_samples(
        out_channels,
        out_rate,
        out_bits,
        &output_samples,
    )?)
}

pub fn measure_dct(
    audio: &PcmAudio,
    payload: &TestPayload,
    config: BlockDctConfig,
    quantization_step: f64,
    transforms: &[Transform],
) -> Vec<RobustnessResult> {
    let samples = audio.to_f64_samples();
    let stego_samples = match embed(&samples, payload, config, quantization_step) {
        Ok(value) => value,
        Err(error) => {
            return transforms
                .iter()
                .map(|transform| RobustnessResult {
                    transform: format!("{transform:?}"),
                    input_samples: samples.len(),
                    output_samples: 0,
                    compared_bits: 0,
                    bit_errors: 0,
                    ber: 1.0,
                    payload_recovered: false,
                    error: Some(error.to_string()),
                })
                .collect();
        }
    };

    let stego_audio = match PcmAudio::from_f64_samples(
        audio.channels(),
        audio.sample_rate(),
        audio.bits_per_sample(),
        &stego_samples,
    ) {
        Ok(value) => value,
        Err(error) => {
            return transforms
                .iter()
                .map(|transform| RobustnessResult {
                    transform: format!("{transform:?}"),
                    input_samples: samples.len(),
                    output_samples: 0,
                    compared_bits: 0,
                    bit_errors: 0,
                    ber: 1.0,
                    payload_recovered: false,
                    error: Some(error.to_string()),
                })
                .collect();
        }
    };

    let original_bits = bytes_to_bits(&payload.encode().unwrap_or_default()).unwrap_or_default();

    transforms
        .iter()
        .map(|transform| {
            let transformed = match apply_transform(transform, &stego_audio) {
                Ok(value) => value,
                Err(error) => {
                    return RobustnessResult {
                        transform: format!("{transform:?}"),
                        input_samples: samples.len(),
                        output_samples: 0,
                        compared_bits: 0,
                        bit_errors: 0,
                        ber: 1.0,
                        payload_recovered: false,
                        error: Some(error.to_string()),
                    };
                }
            };

            let transformed_samples = transformed.to_f64_samples();
            let extracted_bits =
                extract_bits(&transformed_samples, config, quantization_step).unwrap_or_default();
            let compared_bits = original_bits.len().min(extracted_bits.len());
            let bit_errors = original_bits
                .iter()
                .zip(extracted_bits.iter())
                .take(compared_bits)
                .filter(|(left, right)| left != right)
                .count();
            let ber = if compared_bits == 0 {
                1.0
            } else {
                bit_errors as f64 / compared_bits as f64
            };

            let payload_recovered = extract(&transformed_samples, config, quantization_step)
                .map(|extracted| extracted == *payload)
                .unwrap_or(false);

            RobustnessResult {
                transform: format!("{transform:?}"),
                input_samples: samples.len(),
                output_samples: transformed_samples.len(),
                compared_bits,
                bit_errors,
                ber,
                payload_recovered,
                error: None,
            }
        })
        .collect()
}
