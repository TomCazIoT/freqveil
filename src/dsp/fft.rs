use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::sync::Arc;

use super::{zeroed_vec, DspError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FftBlockConfig {
    block_size: usize,
}

impl FftBlockConfig {
    pub fn new(block_size: usize) -> Result<Self, DspError> {
        if block_size < 2 {
            return Err(DspError::SizeTooSmall);
        }
        Ok(Self { block_size })
    }

    pub fn block_size(&self) -> usize {
        self.block_size
    }

    pub fn hop_size(&self) -> usize {
        self.block_size
    }
}

pub struct FftBlock {
    config: FftBlockConfig,
    fft: Arc<dyn Fft<f64>>,
    ifft: Arc<dyn Fft<f64>>,
}

impl FftBlock {
    pub fn new(config: FftBlockConfig) -> Result<Self, DspError> {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(config.block_size);
        let ifft = planner.plan_fft_inverse(config.block_size);
        Ok(Self { config, fft, ifft })
    }

    pub fn config(&self) -> FftBlockConfig {
        self.config
    }

    pub fn analyze(&self, samples: &[f64]) -> Result<FftSpectrum, DspError> {
        let block_size = self.config.block_size;
        let sample_count = samples.len();
        let block_count = if sample_count == 0 {
            0
        } else if sample_count <= block_size {
            1
        } else {
            1 + (sample_count - block_size).div_ceil(block_size)
        };

        let coefficient_count = block_count
            .checked_mul(block_size)
            .ok_or(DspError::SizeOverflow)?;
        let mut coefficients = Vec::new();
        coefficients
            .try_reserve_exact(coefficient_count)
            .map_err(|source| DspError::Allocation {
                count: coefficient_count,
                source,
            })?;
        coefficients.resize(coefficient_count, Complex::new(0.0, 0.0));

        if block_count == 0 {
            return Ok(FftSpectrum {
                block_size,
                sample_count,
                coefficients,
            });
        }

        let mut block = zeroed_complex_vec(block_size)?;
        for block_index in 0..block_count {
            block.fill(Complex::new(0.0, 0.0));
            let start = block_index * block_size;
            for (n, value) in block.iter_mut().enumerate() {
                let index = start + n;
                if let Some(sample) = samples.get(index) {
                    *value = Complex::new(*sample, 0.0);
                }
            }
            self.fft.process(&mut block);
            let offset = block_index * block_size;
            coefficients[offset..offset + block_size].copy_from_slice(&block);
        }

        Ok(FftSpectrum {
            block_size,
            sample_count,
            coefficients,
        })
    }

    pub fn synthesize(&self, spectrum: &FftSpectrum) -> Result<Vec<f64>, DspError> {
        if spectrum.block_size != self.config.block_size {
            return Err(DspError::SpectrumMismatch);
        }
        let block_size = self.config.block_size;
        let sample_count = spectrum.sample_count;
        let block_count = if sample_count == 0 {
            0
        } else if sample_count <= block_size {
            1
        } else {
            1 + (sample_count - block_size).div_ceil(block_size)
        };
        let expected_coefficients = block_count
            .checked_mul(block_size)
            .ok_or(DspError::SizeOverflow)?;
        if spectrum.coefficients.len() != expected_coefficients {
            return Err(DspError::SpectrumMismatch);
        }

        let mut output = zeroed_vec(sample_count)?;
        if sample_count == 0 {
            return Ok(output);
        }

        let mut block = zeroed_complex_vec(block_size)?;
        for block_index in 0..block_count {
            let offset = block_index * block_size;
            block.copy_from_slice(&spectrum.coefficients[offset..offset + block_size]);
            self.ifft.process(&mut block);
            let scale = 1.0 / block_size as f64;
            let start = block_index * block_size;
            for (n, value) in block.iter().enumerate() {
                let index = start + n;
                if index < sample_count {
                    output[index] += value.re * scale;
                }
            }
        }
        Ok(output)
    }

    pub fn selected_bins(&self) -> Vec<usize> {
        selected_bins(self.config.block_size)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FftSpectrum {
    block_size: usize,
    sample_count: usize,
    coefficients: Vec<Complex<f64>>,
}

impl FftSpectrum {
    pub fn block_size(&self) -> usize {
        self.block_size
    }

    pub fn sample_count(&self) -> usize {
        self.sample_count
    }

    pub fn block_count(&self) -> usize {
        self.coefficients.len() / self.block_size
    }

    pub fn block(&self, index: usize) -> Option<&[Complex<f64>]> {
        let start = index.checked_mul(self.block_size)?;
        let end = start.checked_add(self.block_size)?;
        self.coefficients.get(start..end)
    }

    pub fn block_mut(&mut self, index: usize) -> Option<&mut [Complex<f64>]> {
        let start = index.checked_mul(self.block_size)?;
        let end = start.checked_add(self.block_size)?;
        self.coefficients.get_mut(start..end)
    }

    pub fn coefficients(&self) -> &[Complex<f64>] {
        &self.coefficients
    }
}

pub fn selected_bins(block_size: usize) -> Vec<usize> {
    let nyquist = if block_size.is_multiple_of(2) {
        block_size / 2
    } else {
        (block_size - 1) / 2
    };
    (1..=nyquist).collect()
}

fn zeroed_complex_vec(len: usize) -> Result<Vec<Complex<f64>>, DspError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(len)
        .map_err(|source| DspError::Allocation { count: len, source })?;
    values.resize(len, Complex::new(0.0, 0.0));
    Ok(values)
}
