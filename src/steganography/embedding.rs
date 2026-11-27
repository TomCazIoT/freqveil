use crate::dsp::{BlockDct, BlockDctConfig, DspError};
use crate::steganography::capacity::PayloadCapacity;
use crate::steganography::payload::{TestPayload, OVERHEAD_BYTES};
use crate::steganography::{bits_to_bytes, bytes_to_bits, BitError, PayloadError};

use thiserror::Error;

/// Quantization step used for coefficient modulation.
///
/// The step must be large enough for the embedded bit to survive conversion of
/// the reconstructed signal to integer PCM samples. With 64-sample blocks, a
/// sample rounding error of half a unit produces a coefficient error of roughly
/// `sqrt(64) / 2 = 4`; the step leaves a safety margin above that.
pub const QUANTIZATION_STEP: f64 = 16.0;

#[derive(Debug, Error)]
pub enum StegoError {
    #[error("payload needs {needed} coefficient bits but only {available} are available")]
    CapacityExceeded { needed: usize, available: usize },
    #[error("not enough embedded bits to contain a payload header")]
    MissingPayload,
    #[error("embedded payload is truncated")]
    TruncatedPayload,
    #[error("embedded payload size overflows the address space")]
    SizeOverflow,
    #[error("DSP transform failed: {0}")]
    Transform(#[from] DspError),
    #[error("bit packing failed: {0}")]
    Bit(#[from] BitError),
    #[error("payload decoding failed: {0}")]
    Payload(#[from] PayloadError),
}

/// Number of usable coefficient bits for a signal and block configuration.
pub fn embedding_capacity(
    samples: &[f64],
    config: BlockDctConfig,
) -> Result<PayloadCapacity, StegoError> {
    let transform = BlockDct::new(config).map_err(StegoError::Transform)?;
    let blocks = transform.block_count_for(samples.len());
    let usable_bits = blocks
        .checked_mul(config.block_size().saturating_sub(1))
        .ok_or(StegoError::SizeOverflow)?;
    Ok(PayloadCapacity::from_coefficient_bits(usable_bits))
}

/// Embeds a test payload into the AC coefficients of block DCTs.
pub fn embed(
    samples: &[f64],
    payload: &TestPayload,
    config: BlockDctConfig,
    quantization_step: f64,
) -> Result<Vec<f64>, StegoError> {
    let transform = BlockDct::new(config).map_err(StegoError::Transform)?;
    let available_bits =
        transform.block_count_for(samples.len()) * config.block_size().saturating_sub(1);

    let encoded = payload.encode()?;
    let bits = bytes_to_bits(&encoded)?;
    if bits.len() > available_bits {
        return Err(StegoError::CapacityExceeded {
            needed: bits.len(),
            available: available_bits,
        });
    }

    let mut spectrum = transform.analyze(samples).map_err(StegoError::Transform)?;

    let mut bit_index = 0;
    for block_index in 0..spectrum.block_count() {
        let block = spectrum
            .block_mut(block_index)
            .ok_or(StegoError::SizeOverflow)?;
        for coefficient in block.iter_mut().skip(1) {
            if bit_index >= bits.len() {
                break;
            }
            let bit = bits[bit_index];
            let quantized = (*coefficient / quantization_step).round() as i64;
            let adjusted = if (quantized & 1) as u8 == bit {
                quantized
            } else {
                quantized + 1
            };
            *coefficient = adjusted as f64 * quantization_step;
            bit_index += 1;
        }
    }

    transform
        .synthesize(&spectrum)
        .map_err(StegoError::Transform)
}

/// Extracts a test payload from AC coefficients of block DCTs.
pub fn extract(
    samples: &[f64],
    config: BlockDctConfig,
    quantization_step: f64,
) -> Result<TestPayload, StegoError> {
    let bits = extract_bits(samples, config, quantization_step)?;
    decode_payload_from_bits(&bits)
}

/// Extracts raw embedded bits from AC coefficients of block DCTs.
pub fn extract_bits(
    samples: &[f64],
    config: BlockDctConfig,
    quantization_step: f64,
) -> Result<Vec<u8>, StegoError> {
    let transform = BlockDct::new(config).map_err(StegoError::Transform)?;
    let spectrum = transform.analyze(samples).map_err(StegoError::Transform)?;
    let usable_bits = spectrum.block_count() * config.block_size().saturating_sub(1);

    let mut bits = Vec::with_capacity(usable_bits);
    for block_index in 0..spectrum.block_count() {
        let block = spectrum
            .block(block_index)
            .ok_or(StegoError::SizeOverflow)?;
        for coefficient in block.iter().skip(1) {
            let quantized = (*coefficient / quantization_step).round() as i64;
            bits.push((quantized & 1) as u8);
        }
    }
    Ok(bits)
}

fn decode_payload_from_bits(bits: &[u8]) -> Result<TestPayload, StegoError> {
    let header_bits = OVERHEAD_BYTES * 8;
    if bits.len() < header_bits {
        return Err(StegoError::MissingPayload);
    }

    let header_bytes = bits_to_bytes(&bits[..header_bits])?;
    let declared_length = u32::from_le_bytes([
        header_bytes[8],
        header_bytes[9],
        header_bytes[10],
        header_bytes[11],
    ]) as usize;

    let needed_bytes = OVERHEAD_BYTES
        .checked_add(declared_length)
        .ok_or(StegoError::SizeOverflow)?;
    let needed_bits = needed_bytes
        .checked_mul(8)
        .ok_or(StegoError::SizeOverflow)?;
    if needed_bits > bits.len() {
        return Err(StegoError::TruncatedPayload);
    }

    let payload_bytes = bits_to_bytes(&bits[..needed_bits])?;
    TestPayload::decode(&payload_bytes).map_err(StegoError::Payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steganography::payload::PayloadAlgorithm;

    fn signal(length: usize) -> Vec<f64> {
        (0..length)
            .map(|n| {
                let n = n as f64;
                0.7 * (0.071 * n).sin() + 0.2 * (0.193 * n).cos() + 0.05 * (0.017 * n).sin()
            })
            .collect()
    }

    #[test]
    fn embed_and_extract_round_trip_on_f64_signal() {
        let config = BlockDctConfig::rectangular(64).expect("valid config");
        let payload = TestPayload::new(PayloadAlgorithm::BlockDct, b"hello, DCT".to_vec())
            .expect("valid payload");
        let samples = signal(4096);

        let capacity = embedding_capacity(&samples, config).expect("capacity should compute");
        assert!(capacity.can_hold(payload.data().len()));

        let stego =
            embed(&samples, &payload, config, QUANTIZATION_STEP).expect("embedding should succeed");
        assert_eq!(stego.len(), samples.len());

        let extracted =
            extract(&stego, config, QUANTIZATION_STEP).expect("extraction should succeed");
        assert_eq!(extracted, payload);
    }

    #[test]
    fn capacity_exceeded_is_reported_before_embedding() {
        let config = BlockDctConfig::rectangular(64).expect("valid config");
        let samples = signal(64);
        let huge = vec![0u8; 1024];
        let payload = TestPayload::new(PayloadAlgorithm::BlockDct, huge).expect("valid payload");

        assert!(matches!(
            embed(&samples, &payload, config, QUANTIZATION_STEP),
            Err(StegoError::CapacityExceeded { .. })
        ));
    }

    #[test]
    fn unmodified_signal_does_not_decode_as_a_payload() {
        let config = BlockDctConfig::rectangular(64).expect("valid config");
        let samples = signal(4096);
        assert!(extract(&samples, config, QUANTIZATION_STEP).is_err());
    }
}
