//! MP3 round trip used by the robustness laboratory (crate feature `mp3`).

use rusty_mp3::{DecodedAudio, Error as Mp3Error, Mp3Decoder, Mp3Encoder, Mp3EncoderConfig};

use thiserror::Error;

use crate::audio::{AudioError, PcmAudio};

#[derive(Debug, Error)]
pub enum Mp3CodecError {
    #[error("MP3 encoding failed: {0}")]
    Encode(String),
    #[error("MP3 decoding failed: {0}")]
    Decode(String),
    #[error("MP3 decoding produced no samples")]
    Empty,
    #[error("MP3 decoded audio is not valid PCM: {0}")]
    Pcm(#[from] AudioError),
}

/// Encodes interleaved f32 samples in `[-1, 1]` as MP3.
pub fn encode_mp3(
    samples: &[f32],
    channels: u16,
    sample_rate: u32,
    bitrate_kbps: u32,
) -> Result<Vec<u8>, Mp3CodecError> {
    let mut encoder = Mp3Encoder::new(Mp3EncoderConfig {
        bitrate_kbps,
        vbr_quality: None,
    });
    encoder
        .push_pcm_f32(samples, channels, sample_rate)
        .map_err(|error| Mp3CodecError::Encode(error.to_string()))?;
    encoder.finish();

    let mut output = Vec::new();
    loop {
        match encoder.next_packet() {
            Ok(packet) => output.extend_from_slice(&packet),
            Err(Mp3Error::Eof) => break,
            Err(Mp3Error::Again) => break,
            Err(error) => return Err(Mp3CodecError::Encode(error.to_string())),
        }
    }
    if output.is_empty() {
        return Err(Mp3CodecError::Encode("no MP3 packets produced".to_string()));
    }
    Ok(output)
}

/// Decodes MP3 bytes into interleaved f32 samples.
pub fn decode_mp3(bytes: &[u8]) -> Result<(Vec<f32>, u32, u16), Mp3CodecError> {
    let mut decoder = Mp3Decoder::new();
    decoder.push(bytes);
    decoder.flush();

    let mut samples = Vec::new();
    let mut sample_rate = 0u32;
    let mut channels = 0u16;

    loop {
        match decoder.next_frame() {
            Ok(DecodedAudio {
                sample_rate: rate,
                channels: count,
                samples: frame,
            }) => {
                if sample_rate == 0 {
                    sample_rate = rate;
                    channels = count;
                }
                samples.extend_from_slice(&frame);
            }
            Err(Mp3Error::Eof) => break,
            Err(Mp3Error::Again) => break,
            Err(error) => return Err(Mp3CodecError::Decode(error.to_string())),
        }
    }

    if samples.is_empty() {
        return Err(Mp3CodecError::Empty);
    }
    Ok((samples, sample_rate, channels))
}

/// Round-trips a PCM buffer through MP3 at the given bitrate.
///
/// Returns the decoded audio and the number of samples clipped to the PCM
/// range: an MP3 decoder may overshoot full scale. The output is **not**
/// aligned: it starts with the encoder delay and is padded to whole MP3
/// frames (see `robustness::align_to_reference`).
pub fn mp3_roundtrip(
    audio: &PcmAudio,
    bitrate_kbps: u32,
) -> Result<(PcmAudio, usize), Mp3CodecError> {
    let channels = audio.channels();
    let sample_rate = audio.sample_rate();
    let bits = audio.bits_per_sample();
    let samples = audio.to_f64_samples();
    let scale = (1_i64 << (bits - 1)) as f64;

    let mut f32_samples = Vec::with_capacity(samples.len());
    for sample in &samples {
        f32_samples.push((*sample / scale) as f32);
    }

    let bytes = encode_mp3(&f32_samples, channels, sample_rate, bitrate_kbps)?;
    let (decoded, decoded_rate, decoded_channels) = decode_mp3(&bytes)?;

    let mut converted = Vec::with_capacity(decoded.len());
    for sample in &decoded {
        converted.push(f64::from(*sample) * scale);
    }

    Ok(PcmAudio::from_f64_samples_saturating(
        decoded_channels,
        decoded_rate,
        bits,
        &converted,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mp3_round_trip_preserves_length_approximately() {
        let samples: Vec<f64> = (0..4096)
            .map(|n| 1000.0 * (0.071 * n as f64).sin())
            .collect();
        let audio = PcmAudio::from_f64_samples(1, 48_000, 16, &samples).expect("valid audio");
        let (round_tripped, _clipped) =
            mp3_roundtrip(&audio, 128).expect("MP3 round trip should succeed");

        assert_eq!(round_tripped.channels(), 1);
        assert_eq!(round_tripped.sample_rate(), 48_000);
        assert!(round_tripped.samples().len() > 4000);
    }
}
