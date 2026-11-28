use std::path::PathBuf;
use std::process::Command;

use hound::{SampleFormat, WavSpec, WavWriter};

fn write_wav(path: &PathBuf, samples: &[i16], channels: u16, sample_rate: u32) {
    let spec = WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).expect("test WAV should be created");
    for sample in samples {
        writer
            .write_sample(*sample)
            .expect("sample should be written");
    }
    writer.finalize().expect("WAV should be finalized");
}

#[test]
fn compare_reports_metrics_for_identical_and_noisy_signals() {
    let dir = tempfile::tempdir().expect("temp dir should be created");
    let original = dir.path().join("original.wav");
    let modified = dir.path().join("modified.wav");
    let values: Vec<i16> = (0..1000)
        .map(|n| (1000.0 * (n as f64 * 0.1).sin()) as i16)
        .collect();
    write_wav(&original, &values, 1, 48_000);
    write_wav(&modified, &values, 1, 48_000);

    let mut command = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    command.args([
        "compare",
        "--original",
        original.to_str().unwrap(),
        "--modified",
        modified.to_str().unwrap(),
    ]);
    let output = command.output().expect("compare should run");
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("MSE: 0.000000"));
    assert!(stdout.contains("SNR: inf dB"));
    assert!(stdout.contains("max absolute error: 0.000000"));

    let noisy: Vec<i16> = values.iter().map(|value| value + 2).collect();
    write_wav(&modified, &noisy, 1, 48_000);
    let mut command = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    command.args([
        "compare",
        "--original",
        original.to_str().unwrap(),
        "--modified",
        modified.to_str().unwrap(),
    ]);
    let output = command.output().expect("compare should run");
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("MSE: 4.000000"));
    assert!(stdout.contains("max absolute error: 2.000000"));
}

#[test]
fn compare_rejects_incompatible_formats() {
    let dir = tempfile::tempdir().expect("temp dir should be created");
    let left = dir.path().join("left.wav");
    let right = dir.path().join("right.wav");
    write_wav(&left, &[0, 1, 2], 1, 48_000);
    write_wav(&right, &[0, 1, 2, 3], 2, 48_000);

    let mut command = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    command.args([
        "compare",
        "--original",
        left.to_str().unwrap(),
        "--modified",
        right.to_str().unwrap(),
    ]);
    let output = command.output().expect("compare should run");
    assert!(!output.status.success(), "{:?}", output);
}
