//! Frequency-domain building blocks.
//!
//! The transform and framing conventions are documented in
//! `docs/ALGORITHMS.md`. All functions operate on in-memory `f64` buffers and
//! do not depend on the CLI or on audio file decoding.
//!
//! ```
//! use freqveil::dsp::{BlockDct, BlockDctConfig};
//!
//! # fn main() -> Result<(), freqveil::dsp::DspError> {
//! let samples = vec![0.0, 0.25, -0.5, 0.75, 0.0, -0.25, 0.5, -0.75];
//! let transform = BlockDct::new(BlockDctConfig::rectangular(4)?)?;
//! let spectrum = transform.analyze(&samples)?;
//! let reconstructed = transform.synthesize(&spectrum)?;
//! assert_eq!(reconstructed.len(), samples.len());
//! # Ok(())
//! # }
//! ```

mod block;
mod dct;
mod fft;

pub use block::{BlockDct, BlockDctConfig, DctSpectrum, Window};
pub use dct::Dct;
pub use fft::{selected_bins, FftBlock, FftBlockConfig, FftSpectrum};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DspError {
    #[error("DCT size must be at least 2")]
    SizeTooSmall,
    #[error("hop size {hop_size} must be between 1 and block size {block_size}")]
    InvalidHopSize { hop_size: usize, block_size: usize },
    #[error("sine-overlap window requires an even block size, got {0}")]
    OddBlockSizeForSineOverlap(usize),
    #[error("input length {actual} does not match DCT size {expected}")]
    InputLength { actual: usize, expected: usize },
    #[error("spectrum does not match the block transform configuration")]
    SpectrumMismatch,
    #[error("DSP buffer size overflows the address space")]
    SizeOverflow,
    #[error("could not reserve memory for {count} DSP values: {source}")]
    Allocation {
        count: usize,
        #[source]
        source: std::collections::TryReserveError,
    },
    #[error("reconstruction left sample {index} without window coverage")]
    UncoveredSample { index: usize },
}

pub(crate) fn zeroed_vec(len: usize) -> Result<Vec<f64>, DspError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(len)
        .map_err(|source| DspError::Allocation { count: len, source })?;
    values.resize(len, 0.0);
    Ok(values)
}
