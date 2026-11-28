use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, ErrorKind};
use std::path::{Path, PathBuf};

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use thiserror::Error;

pub const MAX_PCM_MEMORY_BYTES: usize = 512 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("failed to read WAV file '{path}': {source}")]
    ReadWav {
        path: PathBuf,
        #[source]
        source: hound::Error,
    },
    #[error("failed to read samples from WAV file '{path}': {source}")]
    ReadSamples {
        path: PathBuf,
        #[source]
        source: hound::Error,
    },
    #[error("failed to create WAV file '{path}': {source}")]
    CreateWav {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to write WAV file '{path}': {source}")]
    WriteWav {
        path: PathBuf,
        #[source]
        source: hound::Error,
    },
    #[error("refusing to overwrite existing file '{0}'")]
    OutputExists(PathBuf),
    #[error("unsupported WAV channel count: {0}; only mono and stereo are supported")]
    UnsupportedChannels(u16),
    #[error("unsupported PCM bit depth: {0}; expected 8, 16, 24, or 32 bits")]
    UnsupportedBitDepth(u16),
    #[error("IEEE float WAV is not supported; integer PCM is required")]
    UnsupportedSampleFormat,
    #[error("WAV sample rate must be greater than zero")]
    InvalidSampleRate,
    #[error("sample count {samples} is not divisible by channel count {channels}")]
    InvalidSampleCount { samples: usize, channels: u16 },
    #[error("decoded PCM data exceeds the {MAX_PCM_MEMORY_BYTES}-byte in-memory limit")]
    AudioTooLarge,
    #[error("sample at index {index} is outside the range for {bits_per_sample}-bit PCM")]
    SampleOutOfRange { index: usize, bits_per_sample: u16 },
    #[error("could not reserve memory for {sample_count} PCM samples: {source}")]
    Allocation {
        sample_count: usize,
        #[source]
        source: std::collections::TryReserveError,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcmAudio {
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    samples: Vec<i32>,
}

impl PcmAudio {
    pub fn new(
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        samples: Vec<i32>,
    ) -> Result<Self, AudioError> {
        validate_spec(channels, sample_rate, bits_per_sample)?;
        validate_sample_count(samples.len(), channels)?;
        validate_memory_size(samples.len())?;

        let min_sample = -(1_i64 << (bits_per_sample - 1));
        let max_sample = (1_i64 << (bits_per_sample - 1)) - 1;
        if let Some((index, _)) = samples.iter().enumerate().find(|(_, sample)| {
            i64::from(**sample) < min_sample || i64::from(**sample) > max_sample
        }) {
            return Err(AudioError::SampleOutOfRange {
                index,
                bits_per_sample,
            });
        }

        Ok(Self {
            channels,
            sample_rate,
            bits_per_sample,
            samples,
        })
    }

    pub fn read_wav(path: impl AsRef<Path>) -> Result<Self, AudioError> {
        let path = path.as_ref();
        let mut reader = WavReader::open(path).map_err(|source| AudioError::ReadWav {
            path: path.to_path_buf(),
            source,
        })?;
        let spec = reader.spec();

        if spec.sample_format != SampleFormat::Int {
            return Err(AudioError::UnsupportedSampleFormat);
        }
        validate_spec(spec.channels, spec.sample_rate, spec.bits_per_sample)?;

        let sample_count = usize::try_from(reader.len()).map_err(|_| AudioError::AudioTooLarge)?;
        validate_sample_count(sample_count, spec.channels)?;
        validate_memory_size(sample_count)?;

        let mut samples = Vec::new();
        samples
            .try_reserve_exact(sample_count)
            .map_err(|source| AudioError::Allocation {
                sample_count,
                source,
            })?;

        for sample in reader.samples::<i32>() {
            samples.push(sample.map_err(|source| AudioError::ReadSamples {
                path: path.to_path_buf(),
                source,
            })?);
        }

        Self::new(
            spec.channels,
            spec.sample_rate,
            spec.bits_per_sample,
            samples,
        )
    }

    pub fn write_wav(&self, path: impl AsRef<Path>) -> Result<(), AudioError> {
        let path = path.as_ref();
        let file = match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(file) => file,
            Err(source) if source.kind() == ErrorKind::AlreadyExists => {
                return Err(AudioError::OutputExists(path.to_path_buf()));
            }
            Err(source) => {
                return Err(AudioError::CreateWav {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };

        let result = write_samples(file, self, path);
        if result.is_err() {
            let _ = fs::remove_file(path);
        }
        result
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn bits_per_sample(&self) -> u16 {
        self.bits_per_sample
    }

    pub fn samples(&self) -> &[i32] {
        &self.samples
    }

    pub fn duration_seconds(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.channels) / f64::from(self.sample_rate)
    }

    /// Converts the stored integer samples to `f64` without scaling.
    pub fn to_f64_samples(&self) -> Vec<f64> {
        self.samples
            .iter()
            .map(|sample| f64::from(*sample))
            .collect()
    }

    /// Builds a PCM audio buffer from `f64` samples.
    ///
    /// Samples are rounded to the nearest integer. A rounded sample outside the
    /// range of the requested bit depth is rejected with
    /// [`AudioError::SampleOutOfRange`]; use
    /// [`PcmAudio::from_f64_samples_saturating`] to clip explicitly instead.
    pub fn from_f64_samples(
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        samples: &[f64],
    ) -> Result<Self, AudioError> {
        // Validate first: the range computation below needs bits_per_sample >= 1.
        validate_spec(channels, sample_rate, bits_per_sample)?;
        let mut converted = Vec::new();
        converted
            .try_reserve_exact(samples.len())
            .map_err(|source| AudioError::Allocation {
                sample_count: samples.len(),
                source,
            })?;

        let minimum = -(1_i64 << (bits_per_sample - 1));
        let maximum = (1_i64 << (bits_per_sample - 1)) - 1;

        for (index, sample) in samples.iter().enumerate() {
            let rounded = sample.round();
            if rounded < minimum as f64 || rounded > maximum as f64 {
                return Err(AudioError::SampleOutOfRange {
                    index,
                    bits_per_sample,
                });
            }
            converted.push(rounded as i32);
        }

        Self::new(channels, sample_rate, bits_per_sample, converted)
    }
}

impl PcmAudio {
    /// Builds a PCM audio buffer from `f64` samples, clipping to the range.
    ///
    /// Samples are rounded to the nearest integer and saturated to the range
    /// of the requested bit depth. Non-finite samples are rejected. Returns
    /// the audio and the number of samples that were clipped, so the caller
    /// can decide whether clipping is acceptable.
    pub fn from_f64_samples_saturating(
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        samples: &[f64],
    ) -> Result<(Self, usize), AudioError> {
        validate_spec(channels, sample_rate, bits_per_sample)?;
        let mut converted = Vec::new();
        converted
            .try_reserve_exact(samples.len())
            .map_err(|source| AudioError::Allocation {
                sample_count: samples.len(),
                source,
            })?;

        let minimum = -(1_i64 << (bits_per_sample - 1)) as f64;
        let maximum = ((1_i64 << (bits_per_sample - 1)) - 1) as f64;
        let mut clipped = 0usize;

        for (index, sample) in samples.iter().enumerate() {
            if !sample.is_finite() {
                return Err(AudioError::SampleOutOfRange {
                    index,
                    bits_per_sample,
                });
            }
            let rounded = sample.round();
            let bounded = rounded.clamp(minimum, maximum);
            if bounded != rounded {
                clipped += 1;
            }
            // The value is integral and within the i32 range of the bit depth.
            converted.push(bounded as i32);
        }

        let audio = Self::new(channels, sample_rate, bits_per_sample, converted)?;
        Ok((audio, clipped))
    }
}

fn validate_spec(channels: u16, sample_rate: u32, bits_per_sample: u16) -> Result<(), AudioError> {
    if channels != 1 && channels != 2 {
        return Err(AudioError::UnsupportedChannels(channels));
    }
    if sample_rate == 0 {
        return Err(AudioError::InvalidSampleRate);
    }
    if !matches!(bits_per_sample, 8 | 16 | 24 | 32) {
        return Err(AudioError::UnsupportedBitDepth(bits_per_sample));
    }
    Ok(())
}

fn validate_sample_count(sample_count: usize, channels: u16) -> Result<(), AudioError> {
    if !sample_count.is_multiple_of(usize::from(channels)) {
        return Err(AudioError::InvalidSampleCount {
            samples: sample_count,
            channels,
        });
    }
    Ok(())
}

fn validate_memory_size(sample_count: usize) -> Result<(), AudioError> {
    let bytes = sample_count
        .checked_mul(std::mem::size_of::<i32>())
        .ok_or(AudioError::AudioTooLarge)?;
    if bytes > MAX_PCM_MEMORY_BYTES {
        return Err(AudioError::AudioTooLarge);
    }
    Ok(())
}

fn write_samples(file: File, audio: &PcmAudio, path: &Path) -> Result<(), AudioError> {
    let spec = WavSpec {
        channels: audio.channels,
        sample_rate: audio.sample_rate,
        bits_per_sample: audio.bits_per_sample,
        sample_format: SampleFormat::Int,
    };
    let mut writer =
        WavWriter::new(BufWriter::new(file), spec).map_err(|source| AudioError::WriteWav {
            path: path.to_path_buf(),
            source,
        })?;

    for sample in &audio.samples {
        writer
            .write_sample(*sample)
            .map_err(|source| AudioError::WriteWav {
                path: path.to_path_buf(),
                source,
            })?;
    }

    writer.finalize().map_err(|source| AudioError::WriteWav {
        path: path.to_path_buf(),
        source,
    })
}
