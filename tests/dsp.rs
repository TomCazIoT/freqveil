use freqveil::dsp::{BlockDct, BlockDctConfig, Dct, DspError, Window};

fn test_signal(length: usize) -> Vec<f64> {
    (0..length)
        .map(|n| {
            let n = n as f64;
            0.7 * (0.071 * n).sin() + 0.2 * (0.193 * n).cos() + 0.05 * (0.017 * n).sin()
        })
        .collect()
}

fn max_abs_error(left: &[f64], right: &[f64]) -> f64 {
    left.iter()
        .zip(right.iter())
        .map(|(left, right)| (left - right).abs())
        .fold(0.0, f64::max)
}

#[test]
fn rectangular_blocks_round_trip_without_length_loss() {
    let config = BlockDctConfig::rectangular(64).expect("valid rectangular config");
    let transform = BlockDct::new(config).expect("valid block DCT");

    for length in [0, 1, 63, 64, 65, 127, 1000] {
        let input = test_signal(length);
        let spectrum = transform.analyze(&input).expect("analysis should succeed");
        assert_eq!(spectrum.sample_count(), length);
        assert_eq!(spectrum.block_count(), length.div_ceil(64));

        let output = transform
            .synthesize(&spectrum)
            .expect("synthesis should succeed");
        assert_eq!(output.len(), length);
        assert!(max_abs_error(&input, &output) < 1e-10);
    }
}

#[test]
fn sine_overlap_blocks_round_trip_without_length_loss() {
    let config = BlockDctConfig::sine_overlap(64).expect("valid sine config");
    let transform = BlockDct::new(config).expect("valid block DCT");

    for length in [0, 1, 31, 32, 63, 64, 65, 127, 128, 129, 1000] {
        let input = test_signal(length);
        let spectrum = transform.analyze(&input).expect("analysis should succeed");
        let output = transform
            .synthesize(&spectrum)
            .expect("synthesis should succeed");

        assert_eq!(output.len(), length);
        assert!(max_abs_error(&input, &output) < 1e-9);
    }
}

#[test]
fn overlapping_rectangular_blocks_round_trip() {
    let config =
        BlockDctConfig::new(32, 16, Window::Rectangular).expect("valid overlapping config");
    let transform = BlockDct::new(config).expect("valid block DCT");
    let input = test_signal(500);
    let spectrum = transform.analyze(&input).expect("analysis should succeed");
    let output = transform
        .synthesize(&spectrum)
        .expect("synthesis should succeed");

    assert_eq!(output.len(), input.len());
    assert!(max_abs_error(&input, &output) < 1e-10);
}

#[test]
fn constant_block_has_only_a_dc_coefficient() {
    let config = BlockDctConfig::rectangular(16).expect("valid rectangular config");
    let transform = BlockDct::new(config).expect("valid block DCT");
    let spectrum = transform
        .analyze(&[1.0; 16])
        .expect("analysis should succeed");

    assert_eq!(spectrum.block_count(), 1);
    let block = spectrum.block(0).expect("first block should exist");
    assert!((block[0] - 4.0).abs() < 1e-12);
    for coefficient in &block[1..] {
        assert!(coefficient.abs() < 1e-12);
    }
    assert!(spectrum.block(1).is_none());
}

#[test]
fn dct_round_trip_and_parseval() {
    let dct = Dct::new(64).expect("valid DCT size");
    let input = test_signal(64);
    let spectrum = dct.forward(&input).expect("forward should succeed");
    let output = dct.inverse(&spectrum).expect("inverse should succeed");

    assert!(max_abs_error(&input, &output) < 1e-12);

    let input_energy: f64 = input.iter().map(|value| value * value).sum();
    let spectrum_energy: f64 = spectrum.iter().map(|value| value * value).sum();
    assert!((input_energy - spectrum_energy).abs() < 1e-12);
}

#[test]
fn rejects_invalid_block_configurations() {
    assert!(matches!(
        BlockDctConfig::rectangular(1),
        Err(DspError::SizeTooSmall)
    ));
    assert!(matches!(
        BlockDctConfig::new(64, 0, Window::Rectangular),
        Err(DspError::InvalidHopSize {
            hop_size: 0,
            block_size: 64
        })
    ));
    assert!(matches!(
        BlockDctConfig::new(64, 65, Window::Rectangular),
        Err(DspError::InvalidHopSize {
            hop_size: 65,
            block_size: 64
        })
    ));
    assert!(matches!(
        BlockDctConfig::sine_overlap(63),
        Err(DspError::OddBlockSizeForSineOverlap(63))
    ));
}

#[test]
fn rejects_mismatched_spectra() {
    let rectangular =
        BlockDct::new(BlockDctConfig::rectangular(64).expect("valid config")).expect("valid DCT");
    let sine =
        BlockDct::new(BlockDctConfig::sine_overlap(64).expect("valid config")).expect("valid DCT");
    let smaller =
        BlockDct::new(BlockDctConfig::rectangular(32).expect("valid config")).expect("valid DCT");

    let spectrum = rectangular
        .analyze(&test_signal(128))
        .expect("analysis should succeed");
    assert!(matches!(
        sine.synthesize(&spectrum),
        Err(DspError::SpectrumMismatch)
    ));
    assert!(matches!(
        smaller.synthesize(&spectrum),
        Err(DspError::SpectrumMismatch)
    ));
}

#[test]
fn dct_rejects_invalid_size_and_input_length() {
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
