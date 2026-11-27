use crate::dsp::DspError;
use crate::dsp::{selected_bins, FftBlock, FftBlockConfig};
use crate::steganography::capacity::PayloadCapacity;
use crate::steganography::payload::{TestPayload, OVERHEAD_BYTES};
use crate::steganography::{bits_to_bytes, bytes_to_bits, BitError, PayloadError};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum FftStegoError {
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

pub const FFT_QUANTIZATION_STEP: f64 = 16.0;

pub fn fft_capacity(samples: &[f64], block_size: usize) -> Result<PayloadCapacity, FftStegoError> {
    let blocks = if samples.is_empty() {
        0
    } else if samples.len() <= block_size {
        1
    } else {
        1 + (samples.len() - block_size).div_ceil(block_size)
    };
    let usable_bits = blocks
        .checked_mul(selected_bins(block_size).len())
        .ok_or(FftStegoError::SizeOverflow)?;
    Ok(PayloadCapacity::from_coefficient_bits(usable_bits))
}

pub fn fft_embed(
    samples: &[f64],
    payload: &TestPayload,
    block_size: usize,
    quantization_step: f64,
) -> Result<Vec<f64>, FftStegoError> {
    let transform = FftBlock::new(FftBlockConfig::new(block_size)?)?;
    let usable_bits = fft_capacity(samples, block_size)?.coefficient_bits();
    let encoded = payload.encode()?;
    let bits = bytes_to_bits(&encoded)?;
    if bits.len() > usable_bits {
        return Err(FftStegoError::CapacityExceeded {
            needed: bits.len(),
            available: usable_bits,
        });
    }

    let mut spectrum = transform
        .analyze(samples)
        .map_err(FftStegoError::Transform)?;
    let bins = selected_bins(block_size);

    let mut bit_index = 0;
    for block_index in 0..spectrum.block_count() {
        let block = spectrum
            .block_mut(block_index)
            .ok_or(FftStegoError::SizeOverflow)?;
        for &bin in &bins {
            if bit_index >= bits.len() {
                break;
            }
            let conjugate = if bin == 0 || bin == block_size / 2 {
                None
            } else {
                Some(block_size - bin)
            };
            let bit = bits[bit_index];
            let quantized = (block[bin].re / quantization_step).round() as i64;
            let adjusted = if (quantized & 1) as u8 == bit {
                quantized
            } else {
                quantized + 1
            };
            let value = adjusted as f64 * quantization_step;
            block[bin].re = value;
            if let Some(conj) = conjugate {
                block[conj].re = value;
            }
            if bin == block_size / 2 {
                block[bin].im = 0.0;
            }
            bit_index += 1;
        }
    }

    transform
        .synthesize(&spectrum)
        .map_err(FftStegoError::Transform)
}

pub fn fft_extract(
    samples: &[f64],
    block_size: usize,
    quantization_step: f64,
) -> Result<TestPayload, FftStegoError> {
    let bits = fft_extract_bits(samples, block_size, quantization_step)?;
    let header_bits = OVERHEAD_BYTES * 8;
    if bits.len() < header_bits {
        return Err(FftStegoError::MissingPayload);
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
        .ok_or(FftStegoError::SizeOverflow)?;
    let needed_bits = needed_bytes
        .checked_mul(8)
        .ok_or(FftStegoError::SizeOverflow)?;
    if needed_bits > bits.len() {
        return Err(FftStegoError::TruncatedPayload);
    }
    let payload_bytes = bits_to_bytes(&bits[..needed_bits])?;
    TestPayload::decode(&payload_bytes).map_err(FftStegoError::Payload)
}

pub fn fft_extract_bits(
    samples: &[f64],
    block_size: usize,
    quantization_step: f64,
) -> Result<Vec<u8>, FftStegoError> {
    let transform = FftBlock::new(FftBlockConfig::new(block_size)?)?;
    let spectrum = transform
        .analyze(samples)
        .map_err(FftStegoError::Transform)?;
    let bins = selected_bins(block_size);
    let usable_bits = spectrum.block_count() * bins.len();

    let mut bits = Vec::with_capacity(usable_bits);
    for block_index in 0..spectrum.block_count() {
        let block = spectrum
            .block(block_index)
            .ok_or(FftStegoError::SizeOverflow)?;
        for &bin in &bins {
            let quantized = (block[bin].re / quantization_step).round() as i64;
            bits.push((quantized & 1) as u8);
        }
    }
    Ok(bits)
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
    fn fft_embed_and_extract_round_trip() {
        let block_size = 64;
        let payload = TestPayload::new(PayloadAlgorithm::BlockDct, b"fft payload".to_vec())
            .expect("valid payload");
        let samples = signal(4096);
        let capacity = fft_capacity(&samples, block_size).expect("capacity");
        assert!(capacity.can_hold(payload.data().len()));

        let stego = fft_embed(&samples, &payload, block_size, FFT_QUANTIZATION_STEP)
            .expect("embedding should succeed");
        let extracted = fft_extract(&stego, block_size, FFT_QUANTIZATION_STEP)
            .expect("extraction should succeed");
        assert_eq!(extracted, payload);
    }

    #[test]
    fn fft_unmodified_signal_does_not_decode() {
        let samples = signal(4096);
        assert!(fft_extract(&samples, 64, FFT_QUANTIZATION_STEP).is_err());
    }
}
