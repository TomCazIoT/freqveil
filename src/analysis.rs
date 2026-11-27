use std::fmt;

use crate::audio::PcmAudio;

#[derive(Debug)]
pub enum AnalysisError {
    IncompatibleFormat(String),
    EmptyInput,
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IncompatibleFormat(reason) => {
                write!(formatter, "incompatible audio formats: {reason}")
            }
            Self::EmptyInput => write!(formatter, "at least one audio file is empty"),
        }
    }
}

impl std::error::Error for AnalysisError {}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioComparison {
    pub original_samples: usize,
    pub modified_samples: usize,
    pub compared_samples: usize,
    pub original_duration_seconds: f64,
    pub modified_duration_seconds: f64,
    pub original_rms: f64,
    pub modified_rms: f64,
    pub level_difference_db: f64,
    pub mse: f64,
    pub snr_db: f64,
    pub max_absolute_error: f64,
}

pub fn compare_audio(
    original: &PcmAudio,
    modified: &PcmAudio,
) -> Result<AudioComparison, AnalysisError> {
    if original.channels() != modified.channels() {
        return Err(AnalysisError::IncompatibleFormat(format!(
            "channel counts differ ({} vs {})",
            original.channels(),
            modified.channels()
        )));
    }
    if original.sample_rate() != modified.sample_rate() {
        return Err(AnalysisError::IncompatibleFormat(format!(
            "sample rates differ ({} vs {})",
            original.sample_rate(),
            modified.sample_rate()
        )));
    }
    if original.bits_per_sample() != modified.bits_per_sample() {
        return Err(AnalysisError::IncompatibleFormat(format!(
            "bit depths differ ({} vs {})",
            original.bits_per_sample(),
            modified.bits_per_sample()
        )));
    }

    let original_samples = original.samples();
    let modified_samples = modified.samples();
    let compared_samples = original_samples.len().min(modified_samples.len());
    if compared_samples == 0 {
        return Err(AnalysisError::EmptyInput);
    }

    let mut squared_error_sum = 0.0;
    let mut original_energy = 0.0;
    let mut modified_energy = 0.0;
    let mut max_absolute_error = 0.0_f64;

    for index in 0..compared_samples {
        let original_value = f64::from(original_samples[index]);
        let modified_value = f64::from(modified_samples[index]);
        let error = modified_value - original_value;

        squared_error_sum += error * error;
        original_energy += original_value * original_value;
        modified_energy += modified_value * modified_value;
        max_absolute_error = max_absolute_error.max(error.abs());
    }

    let count = compared_samples as f64;
    let mse = squared_error_sum / count;
    let snr_db = if mse == 0.0 {
        f64::INFINITY
    } else if original_energy == 0.0 {
        0.0
    } else {
        10.0 * (original_energy / squared_error_sum).log10()
    };

    let original_rms = (original_energy / count).sqrt();
    let modified_rms = (modified_energy / count).sqrt();
    let level_difference_db = if original_rms > 0.0 && modified_rms > 0.0 {
        20.0 * (modified_rms / original_rms).log10()
    } else {
        0.0
    };

    Ok(AudioComparison {
        original_samples: original_samples.len(),
        modified_samples: modified_samples.len(),
        compared_samples,
        original_duration_seconds: original.duration_seconds(),
        modified_duration_seconds: modified.duration_seconds(),
        original_rms,
        modified_rms,
        level_difference_db,
        mse,
        snr_db,
        max_absolute_error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::PcmAudio;

    #[test]
    fn identical_signals_have_infinite_snr_and_zero_error() {
        let audio = PcmAudio::new(1, 48_000, 16, vec![1, -2, 3, -4]).expect("valid PCM");
        let comparison = compare_audio(&audio, &audio).expect("comparison should succeed");

        assert_eq!(comparison.compared_samples, 4);
        assert_eq!(comparison.mse, 0.0);
        assert!(comparison.snr_db.is_infinite());
        assert_eq!(comparison.max_absolute_error, 0.0);
        assert_eq!(comparison.level_difference_db, 0.0);
    }

    #[test]
    fn known_error_produces_expected_mse_and_snr() {
        let original = PcmAudio::new(1, 48_000, 16, vec![10, 0, -10, 0]).expect("valid PCM");
        let modified = PcmAudio::new(1, 48_000, 16, vec![12, 0, -8, 0]).expect("valid PCM");
        let comparison = compare_audio(&original, &modified).expect("comparison should succeed");

        assert_eq!(comparison.mse, 2.0);
        assert_eq!(comparison.max_absolute_error, 2.0);
        let expected_snr = 10.0 * (200.0_f64 / 8.0).log10();
        assert!((comparison.snr_db - expected_snr).abs() < 1e-12);
    }

    #[test]
    fn incompatible_formats_are_rejected() {
        let left = PcmAudio::new(1, 48_000, 16, vec![0, 0]).expect("valid PCM");
        let right = PcmAudio::new(2, 48_000, 16, vec![0, 0, 0, 0]).expect("valid PCM");
        assert!(matches!(
            compare_audio(&left, &right),
            Err(AnalysisError::IncompatibleFormat(_))
        ));
    }
}
