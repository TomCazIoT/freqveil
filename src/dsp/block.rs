use std::f64::consts::PI;

use super::dct::Dct;
use super::{zeroed_vec, DspError};

/// Analysis and synthesis window applied to every block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// No taper. Use a hop equal to the block size for independent blocks.
    Rectangular,
    /// `sin(pi * (n + 0.5) / block_size)`, suitable for 50 % overlap.
    Sine,
}

/// Block size, hop size and window of a block DCT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockDctConfig {
    block_size: usize,
    hop_size: usize,
    window: Window,
}

impl BlockDctConfig {
    pub fn new(block_size: usize, hop_size: usize, window: Window) -> Result<Self, DspError> {
        if block_size < 2 {
            return Err(DspError::SizeTooSmall);
        }
        if hop_size == 0 || hop_size > block_size {
            return Err(DspError::InvalidHopSize {
                hop_size,
                block_size,
            });
        }
        Ok(Self {
            block_size,
            hop_size,
            window,
        })
    }

    /// Non-overlapping rectangular blocks.
    pub fn rectangular(block_size: usize) -> Result<Self, DspError> {
        Self::new(block_size, block_size, Window::Rectangular)
    }

    /// Sine-windowed blocks with 50 % overlap.
    pub fn sine_overlap(block_size: usize) -> Result<Self, DspError> {
        if block_size < 2 {
            return Err(DspError::SizeTooSmall);
        }
        if !block_size.is_multiple_of(2) {
            return Err(DspError::OddBlockSizeForSineOverlap(block_size));
        }
        Self::new(block_size, block_size / 2, Window::Sine)
    }

    pub fn block_size(&self) -> usize {
        self.block_size
    }

    pub fn hop_size(&self) -> usize {
        self.hop_size
    }

    pub fn window(&self) -> Window {
        self.window
    }
}

/// Coefficients produced by [`BlockDct::analyze`].
///
/// Coefficients are stored block by block, with `block_size` values per block.
/// The original sample count is retained so that synthesis returns exactly the
/// same number of samples, including a final partial block.
#[derive(Clone, Debug, PartialEq)]
pub struct DctSpectrum {
    block_size: usize,
    hop_size: usize,
    window: Window,
    sample_count: usize,
    coefficients: Vec<f64>,
}

impl DctSpectrum {
    pub fn block_size(&self) -> usize {
        self.block_size
    }

    pub fn hop_size(&self) -> usize {
        self.hop_size
    }

    pub fn window(&self) -> Window {
        self.window
    }

    pub fn sample_count(&self) -> usize {
        self.sample_count
    }

    pub fn block_count(&self) -> usize {
        self.coefficients.len() / self.block_size
    }

    pub fn coefficients(&self) -> &[f64] {
        &self.coefficients
    }

    pub fn block(&self, index: usize) -> Option<&[f64]> {
        let start = index.checked_mul(self.block_size)?;
        let end = start.checked_add(self.block_size)?;
        self.coefficients.get(start..end)
    }

    pub fn block_mut(&mut self, index: usize) -> Option<&mut [f64]> {
        let start = index.checked_mul(self.block_size)?;
        let end = start.checked_add(self.block_size)?;
        self.coefficients.get_mut(start..end)
    }
}

/// Block-wise DCT analysis and synthesis.
pub struct BlockDct {
    config: BlockDctConfig,
    window: Vec<f64>,
    dct: Dct,
}

impl BlockDct {
    pub fn new(config: BlockDctConfig) -> Result<Self, DspError> {
        let mut window = zeroed_vec(config.block_size)?;
        match config.window {
            Window::Rectangular => window.fill(1.0),
            Window::Sine => {
                let length = config.block_size as f64;
                for (n, value) in window.iter_mut().enumerate() {
                    *value = (PI * (n as f64 + 0.5) / length).sin();
                }
            }
        }

        let dct = Dct::new(config.block_size)?;
        Ok(Self {
            config,
            window,
            dct,
        })
    }

    pub fn config(&self) -> BlockDctConfig {
        self.config
    }

    pub fn block_count_for(&self, sample_count: usize) -> usize {
        block_count(sample_count, self.config.block_size, self.config.hop_size).unwrap_or(0)
    }

    /// Transforms `samples` into blocks of orthonormal DCT-II coefficients.
    ///
    /// A final partial block is zero-padded before the transform. The padding
    /// is not written back by [`BlockDct::synthesize`].
    pub fn analyze(&self, samples: &[f64]) -> Result<DctSpectrum, DspError> {
        let block_size = self.config.block_size;
        let hop_size = self.config.hop_size;
        let sample_count = samples.len();
        let block_count = block_count(sample_count, block_size, hop_size)?;
        let coefficient_count = block_count
            .checked_mul(block_size)
            .ok_or(DspError::SizeOverflow)?;

        let mut coefficients = zeroed_vec(coefficient_count)?;
        if block_count == 0 {
            return Ok(DctSpectrum {
                block_size,
                hop_size,
                window: self.config.window,
                sample_count,
                coefficients,
            });
        }

        let mut block = zeroed_vec(block_size)?;
        let mut scratch = zeroed_vec(self.dct.scratch_len())?;

        for block_index in 0..block_count {
            block.fill(0.0);
            let start = block_index
                .checked_mul(hop_size)
                .ok_or(DspError::SizeOverflow)?;

            for (n, value) in block.iter_mut().enumerate() {
                let Some(index) = start.checked_add(n) else {
                    break;
                };
                if let Some(sample) = samples.get(index) {
                    *value = sample * self.window[n];
                }
            }

            self.dct.forward_in_place(&mut block, &mut scratch);

            let offset = block_index
                .checked_mul(block_size)
                .ok_or(DspError::SizeOverflow)?;
            coefficients[offset..offset + block_size].copy_from_slice(&block);
        }

        Ok(DctSpectrum {
            block_size,
            hop_size,
            window: self.config.window,
            sample_count,
            coefficients,
        })
    }

    /// Reconstructs samples from a spectrum produced by [`BlockDct::analyze`].
    ///
    /// Each inverse block is windowed, overlap-added, then divided by the
    /// accumulated squared window. The division normalises the signal at the
    /// edges, where fewer blocks contribute.
    pub fn synthesize(&self, spectrum: &DctSpectrum) -> Result<Vec<f64>, DspError> {
        let block_size = self.config.block_size;
        let hop_size = self.config.hop_size;

        if spectrum.block_size != block_size
            || spectrum.hop_size != hop_size
            || spectrum.window != self.config.window
        {
            return Err(DspError::SpectrumMismatch);
        }

        let sample_count = spectrum.sample_count;
        let expected_blocks = block_count(sample_count, block_size, hop_size)?;
        let expected_coefficients = expected_blocks
            .checked_mul(block_size)
            .ok_or(DspError::SizeOverflow)?;
        if spectrum.coefficients.len() != expected_coefficients {
            return Err(DspError::SpectrumMismatch);
        }

        let mut output = zeroed_vec(sample_count)?;
        let mut accumulated_weight = zeroed_vec(sample_count)?;
        if sample_count == 0 {
            return Ok(output);
        }

        let mut block = zeroed_vec(block_size)?;
        let mut scratch = zeroed_vec(self.dct.scratch_len())?;

        for block_index in 0..expected_blocks {
            let offset = block_index
                .checked_mul(block_size)
                .ok_or(DspError::SizeOverflow)?;
            block.copy_from_slice(&spectrum.coefficients[offset..offset + block_size]);
            self.dct.inverse_in_place(&mut block, &mut scratch);

            let start = block_index
                .checked_mul(hop_size)
                .ok_or(DspError::SizeOverflow)?;
            for (n, value) in block.iter().enumerate() {
                let Some(index) = start.checked_add(n) else {
                    break;
                };
                if index < sample_count {
                    let weight = self.window[n];
                    output[index] += value * weight;
                    accumulated_weight[index] += weight * weight;
                }
            }
        }

        for (index, (sample, weight)) in
            output.iter_mut().zip(accumulated_weight.iter()).enumerate()
        {
            if *weight <= 0.0 {
                return Err(DspError::UncoveredSample { index });
            }
            *sample /= *weight;
        }

        Ok(output)
    }
}

fn block_count(sample_count: usize, block_size: usize, hop_size: usize) -> Result<usize, DspError> {
    if sample_count == 0 {
        return Ok(0);
    }
    if sample_count <= block_size {
        return Ok(1);
    }
    let extra_hops = (sample_count - block_size).div_ceil(hop_size);
    extra_hops.checked_add(1).ok_or(DspError::SizeOverflow)
}
