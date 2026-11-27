use std::sync::Arc;

use rustdct::{DctPlanner, TransformType2And3};

use super::{zeroed_vec, DspError};

/// Orthonormal DCT-II / DCT-III pair of a fixed size.
///
/// The forward transform computes the orthonormal DCT-II and [`Dct::inverse`]
/// computes the matching orthonormal DCT-III. With these normalisations the
/// pair preserves energy, and the inverse transform recovers the input up to
/// floating-point error.
pub struct Dct {
    size: usize,
    transform: Arc<dyn TransformType2And3<f64>>,
    scratch_len: usize,
    forward_scale: Vec<f64>,
    inverse_scale: Vec<f64>,
}

impl std::fmt::Debug for Dct {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Dct")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Dct {
    pub fn new(size: usize) -> Result<Self, DspError> {
        if size < 2 {
            return Err(DspError::SizeTooSmall);
        }

        let mut planner = DctPlanner::<f64>::new();
        let transform = planner.plan_dct2(size);
        let scratch_len = transform.get_scratch_len();

        let mut forward_scale = zeroed_vec(size)?;
        let mut inverse_scale = zeroed_vec(size)?;
        let length = size as f64;
        let dc_scale = (1.0 / length).sqrt();
        let ac_scale = (2.0 / length).sqrt();
        forward_scale[0] = dc_scale;
        inverse_scale[0] = 2.0 * dc_scale;
        for (forward, inverse) in forward_scale[1..]
            .iter_mut()
            .zip(inverse_scale[1..].iter_mut())
        {
            *forward = ac_scale;
            *inverse = ac_scale;
        }

        Ok(Self {
            size,
            transform,
            scratch_len,
            forward_scale,
            inverse_scale,
        })
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn forward(&self, input: &[f64]) -> Result<Vec<f64>, DspError> {
        if input.len() != self.size {
            return Err(DspError::InputLength {
                actual: input.len(),
                expected: self.size,
            });
        }

        let mut buffer = zeroed_vec(self.size)?;
        buffer.copy_from_slice(input);
        let mut scratch = zeroed_vec(self.scratch_len)?;
        self.forward_in_place(&mut buffer, &mut scratch);
        Ok(buffer)
    }

    pub fn inverse(&self, input: &[f64]) -> Result<Vec<f64>, DspError> {
        if input.len() != self.size {
            return Err(DspError::InputLength {
                actual: input.len(),
                expected: self.size,
            });
        }

        let mut buffer = zeroed_vec(self.size)?;
        buffer.copy_from_slice(input);
        let mut scratch = zeroed_vec(self.scratch_len)?;
        self.inverse_in_place(&mut buffer, &mut scratch);
        Ok(buffer)
    }

    pub(crate) fn scratch_len(&self) -> usize {
        self.scratch_len
    }

    pub(crate) fn forward_in_place(&self, buffer: &mut [f64], scratch: &mut [f64]) {
        debug_assert_eq!(buffer.len(), self.size);
        debug_assert!(scratch.len() >= self.scratch_len);

        self.transform
            .process_dct2_with_scratch(buffer, &mut scratch[..self.scratch_len]);
        for (value, scale) in buffer.iter_mut().zip(self.forward_scale.iter()) {
            *value *= *scale;
        }
    }

    pub(crate) fn inverse_in_place(&self, buffer: &mut [f64], scratch: &mut [f64]) {
        debug_assert_eq!(buffer.len(), self.size);
        debug_assert!(scratch.len() >= self.scratch_len);

        for (value, scale) in buffer.iter_mut().zip(self.inverse_scale.iter()) {
            *value *= *scale;
        }
        self.transform
            .process_dct3_with_scratch(buffer, &mut scratch[..self.scratch_len]);
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    fn max_abs_error(left: &[f64], right: &[f64]) -> f64 {
        left.iter()
            .zip(right.iter())
            .map(|(left, right)| (left - right).abs())
            .fold(0.0, f64::max)
    }

    #[test]
    fn constant_input_has_only_a_dc_coefficient() {
        let dct = Dct::new(8).expect("valid DCT size");
        let spectrum = dct.forward(&[1.0; 8]).expect("valid input length");

        assert!((spectrum[0] - 8.0_f64.sqrt()).abs() < 1e-12);
        for coefficient in &spectrum[1..] {
            assert!(coefficient.abs() < 1e-12);
        }
    }

    #[test]
    fn impulse_matches_the_orthonormal_definition() {
        let dct = Dct::new(8).expect("valid DCT size");
        let mut impulse = [0.0; 8];
        impulse[0] = 1.0;
        let spectrum = dct.forward(&impulse).expect("valid input length");

        for (k, coefficient) in spectrum.iter().enumerate() {
            let scale = if k == 0 {
                (1.0 / 8.0_f64).sqrt()
            } else {
                (2.0 / 8.0_f64).sqrt()
            };
            let expected = scale * (PI / 8.0 * 0.5 * k as f64).cos();
            assert!((coefficient - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn round_trip_preserves_signal_and_energy() {
        let dct = Dct::new(64).expect("valid DCT size");
        let input: Vec<f64> = (0..64)
            .map(|n| {
                let n = n as f64;
                0.7 * (0.13 * n).sin() + 0.2 * (0.31 * n).cos() - 0.1
            })
            .collect();
        let spectrum = dct.forward(&input).expect("valid input length");
        let output = dct.inverse(&spectrum).expect("valid coefficient length");

        assert!(max_abs_error(&input, &output) < 1e-12);

        let input_energy: f64 = input.iter().map(|value| value * value).sum();
        let output_energy: f64 = spectrum.iter().map(|value| value * value).sum();
        assert!((input_energy - output_energy).abs() < 1e-12);
    }

    #[test]
    fn round_trip_holds_for_small_and_non_power_of_two_sizes() {
        for size in 2..=33 {
            let dct = Dct::new(size).expect("valid DCT size");
            let input: Vec<f64> = (0..size)
                .map(|n| ((n * 7 + 3) as f64 * 0.37).sin())
                .collect();
            let spectrum = dct.forward(&input).expect("valid input length");
            let output = dct.inverse(&spectrum).expect("valid coefficient length");
            assert!(
                max_abs_error(&input, &output) < 1e-12,
                "round trip failed for size {size}"
            );
        }
    }

    #[test]
    fn rejects_invalid_size_and_input_length() {
        assert!(matches!(Dct::new(0), Err(DspError::SizeTooSmall)));
        assert!(matches!(Dct::new(1), Err(DspError::SizeTooSmall)));

        let dct = Dct::new(8).expect("valid DCT size");
        assert!(matches!(
            dct.forward(&[0.0; 7]),
            Err(DspError::InputLength {
                actual: 7,
                expected: 8
            })
        ));
        assert!(matches!(
            dct.inverse(&[0.0; 9]),
            Err(DspError::InputLength {
                actual: 9,
                expected: 8
            })
        ));
    }
}
