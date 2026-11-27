use crate::dsp::{BlockDct, BlockDctConfig, DspError};
use crate::steganography::capacity::PayloadCapacity;
use crate::steganography::payload::{TestPayload, HEADER_LEN, OVERHEAD_BYTES};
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
    #[error("no freqveil payload found (signature not present)")]
    NoPayload,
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

/// Number of blocks that lie entirely inside the signal.
///
/// A final partial block is zero-padded by the analysis and only its first
/// samples are written back by the synthesis. After re-analysis its
/// coefficients differ from the embedded ones, so it cannot carry bits.
pub(crate) fn full_block_count(sample_count: usize, block_size: usize, hop_size: usize) -> usize {
    if hop_size == 0 || sample_count < block_size {
        return 0;
    }
    (sample_count - block_size) / hop_size + 1
}

/// Moves `coefficient` to the nearest multiple of `step` whose index parity
/// equals `bit`.
///
/// When the nearest multiple already has the right parity it is used. Otherwise
/// the neighbour on the side of the residual is chosen, which bounds the
/// modification by `step` and avoids a systematic upward bias. The decoder only
/// reads the parity, so both neighbours decode identically.
pub(crate) fn qim_embed(coefficient: f64, bit: u8, step: f64) -> f64 {
    let scaled = coefficient / step;
    let quantized = scaled.round() as i64;
    let adjusted = if (quantized & 1) as u8 == bit {
        quantized
    } else if scaled >= quantized as f64 {
        quantized + 1
    } else {
        quantized - 1
    };
    adjusted as f64 * step
}

/// Reads the bit carried by a QIM-modulated coefficient.
pub(crate) fn qim_extract(coefficient: f64, step: f64) -> u8 {
    ((coefficient / step).round() as i64 & 1) as u8
}

/// Number of usable coefficient bits for a signal and block configuration.
///
/// Only complete blocks are counted; see [`full_block_count`].
pub fn embedding_capacity(
    samples: &[f64],
    config: BlockDctConfig,
) -> Result<PayloadCapacity, StegoError> {
    let blocks = full_block_count(samples.len(), config.block_size(), config.hop_size());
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
    let encoded = payload.encode()?;
    let bits = bytes_to_bits(&encoded)?;
    embed_bits(samples, &bits, config, quantization_step)
}

/// Embeds raw bits into the AC coefficients of complete block DCTs.
///
/// Bits fill the AC coefficients `1..N` of block 0, then block 1, and so on.
/// Every value of `bits` must be 0 or 1.
pub fn embed_bits(
    samples: &[f64],
    bits: &[u8],
    config: BlockDctConfig,
    quantization_step: f64,
) -> Result<Vec<f64>, StegoError> {
    let available_bits = embedding_capacity(samples, config)?.coefficient_bits();
    if bits.len() > available_bits {
        return Err(StegoError::CapacityExceeded {
            needed: bits.len(),
            available: available_bits,
        });
    }

    let transform = BlockDct::new(config).map_err(StegoError::Transform)?;
    let mut spectrum = transform.analyze(samples).map_err(StegoError::Transform)?;

    let mut bit_iter = bits.iter();
    'blocks: for block_index in 0..spectrum.block_count() {
        let block = spectrum
            .block_mut(block_index)
            .ok_or(StegoError::SizeOverflow)?;
        for coefficient in block.iter_mut().skip(1) {
            let Some(&bit) = bit_iter.next() else {
                break 'blocks;
            };
            *coefficient = qim_embed(*coefficient, bit, quantization_step);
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

/// Extracts raw embedded bits from AC coefficients of complete block DCTs.
pub fn extract_bits(
    samples: &[f64],
    config: BlockDctConfig,
    quantization_step: f64,
) -> Result<Vec<u8>, StegoError> {
    let transform = BlockDct::new(config).map_err(StegoError::Transform)?;
    let spectrum = transform.analyze(samples).map_err(StegoError::Transform)?;
    let full_blocks = full_block_count(samples.len(), config.block_size(), config.hop_size());
    let usable_bits = embedding_capacity(samples, config)?.coefficient_bits();

    let mut bits = Vec::with_capacity(usable_bits);
    for block_index in 0..full_blocks {
        let block = spectrum
            .block(block_index)
            .ok_or(StegoError::SizeOverflow)?;
        for coefficient in block.iter().skip(1) {
            bits.push(qim_extract(*coefficient, quantization_step));
        }
    }
    Ok(bits)
}

/// Rebuilds a test payload from extracted bits.
///
/// The header (signature, version, algorithm, flags) is validated before the
/// declared length is used, so a signal without payload is reported as
/// [`StegoError::NoPayload`].
pub(crate) fn decode_payload_from_bits(bits: &[u8]) -> Result<TestPayload, StegoError> {
    let header_bits = HEADER_LEN * 8;
    if bits.len() < header_bits {
        return Err(StegoError::MissingPayload);
    }

    let header_bytes = bits_to_bytes(&bits[..header_bits])?;
    let (_, declared_length) = match TestPayload::validate_header(&header_bytes) {
        Ok(header) => header,
        Err(PayloadError::InvalidMagic) => return Err(StegoError::NoPayload),
        Err(error) => return Err(StegoError::Payload(error)),
    };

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
        assert!(matches!(
            extract(&samples, config, QUANTIZATION_STEP),
            Err(StegoError::NoPayload)
        ));
    }

    #[test]
    fn capacity_excludes_a_final_partial_block() {
        let config = BlockDctConfig::rectangular(64).expect("valid config");
        let capacity = embedding_capacity(&signal(64 * 10 + 37), config).expect("capacity");
        assert_eq!(capacity.coefficient_bits(), 10 * 63);
        let capacity = embedding_capacity(&signal(63), config).expect("capacity");
        assert_eq!(capacity.coefficient_bits(), 0);
    }

    #[test]
    fn maximum_payload_round_trips_when_length_is_not_a_block_multiple() {
        let config = BlockDctConfig::rectangular(64).expect("valid config");
        let samples: Vec<f64> = signal(4096 + 37).iter().map(|v| v * 1000.0).collect();
        let capacity = embedding_capacity(&samples, config).expect("capacity");
        let payload = TestPayload::new(
            PayloadAlgorithm::BlockDct,
            vec![0xa5; capacity.payload_bytes()],
        )
        .expect("valid payload");

        let stego =
            embed(&samples, &payload, config, QUANTIZATION_STEP).expect("embedding should succeed");
        let rounded: Vec<f64> = stego.iter().map(|v| v.round()).collect();
        let extracted =
            extract(&rounded, config, QUANTIZATION_STEP).expect("extraction should succeed");
        assert_eq!(extracted, payload);
    }

    #[test]
    fn qim_moves_to_the_nearest_lattice_point_with_the_right_parity() {
        let step = QUANTIZATION_STEP;
        for &coefficient in &[-40.3, -17.0, -8.1, -0.2, 0.0, 3.9, 7.9, 8.1, 23.5, 100.0] {
            for bit in [0u8, 1] {
                let modulated = qim_embed(coefficient, bit, step);
                assert_eq!(qim_extract(modulated, step), bit);
                assert!(
                    (modulated - coefficient).abs() <= step + 1e-9,
                    "{coefficient} -> {modulated}"
                );
            }
        }
        // 8.1 / 16 = 0.506 rounds to the odd index 1; for bit 0 the residual
        // is negative, so the lower even neighbour (0) is used. 23.5 / 16 =
        // 1.469 has a positive residual, so the upper neighbour (32) is used.
        assert_eq!(qim_embed(8.1, 0, step), 0.0);
        assert_eq!(qim_embed(23.5, 0, step), 32.0);
    }
}
