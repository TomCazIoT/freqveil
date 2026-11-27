use crate::dsp::DspError;
use crate::dsp::{selected_bins, FftBlock, FftBlockConfig};
use crate::steganography::capacity::PayloadCapacity;
use crate::steganography::embedding::{
    decode_payload_from_bits, full_block_count, qim_embed, qim_extract, StegoError,
};
use crate::steganography::payload::TestPayload;
use crate::steganography::{bytes_to_bits, BitError, PayloadError};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum FftStegoError {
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

pub const FFT_QUANTIZATION_STEP: f64 = 16.0;

pub fn fft_capacity(samples: &[f64], block_size: usize) -> Result<PayloadCapacity, FftStegoError> {
    // Only complete blocks can carry bits: a zero-padded final block is not
    // reproduced by the synthesis.
    let blocks = full_block_count(samples.len(), block_size, block_size);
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

    let mut bit_iter = bits.iter();
    'blocks: for block_index in 0..spectrum.block_count() {
        let block = spectrum
            .block_mut(block_index)
            .ok_or(FftStegoError::SizeOverflow)?;
        for &bin in &bins {
            let Some(&bit) = bit_iter.next() else {
                break 'blocks;
            };
            let conjugate = if bin == 0 || bin == block_size / 2 {
                None
            } else {
                Some(block_size - bin)
            };
            let value = qim_embed(block[bin].re, bit, quantization_step);
            block[bin].re = value;
            if let Some(conj) = conjugate {
                block[conj].re = value;
            }
            if bin == block_size / 2 {
                block[bin].im = 0.0;
            }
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
    decode_payload_from_bits(&bits).map_err(FftStegoError::from)
}

impl From<StegoError> for FftStegoError {
    fn from(error: StegoError) -> Self {
        match error {
            StegoError::CapacityExceeded { needed, available } => {
                Self::CapacityExceeded { needed, available }
            }
            StegoError::MissingPayload => Self::MissingPayload,
            StegoError::NoPayload => Self::NoPayload,
            StegoError::TruncatedPayload => Self::TruncatedPayload,
            StegoError::SizeOverflow => Self::SizeOverflow,
            StegoError::Transform(error) => Self::Transform(error),
            StegoError::Bit(error) => Self::Bit(error),
            StegoError::Payload(error) => Self::Payload(error),
        }
    }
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
    let full_blocks = full_block_count(samples.len(), block_size, block_size);
    let usable_bits = full_blocks
        .checked_mul(bins.len())
        .ok_or(FftStegoError::SizeOverflow)?;

    let mut bits = Vec::with_capacity(usable_bits);
    for block_index in 0..full_blocks {
        let block = spectrum
            .block(block_index)
            .ok_or(FftStegoError::SizeOverflow)?;
        for &bin in &bins {
            bits.push(qim_extract(block[bin].re, quantization_step));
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
