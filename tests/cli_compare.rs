use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use hound::{SampleFormat, WavSpec, WavWriter};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "freqveil-compare-{}-{id}-{name}",
        std::process::id()
    ))
}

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
    let original = temp_path("original.wav");
    let modified = temp_path("modified.wav");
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

    let _ = fs::remove_file(original);
    let _ = fs::remove_file(modified);
}

#[test]
fn compare_rejects_incompatible_formats() {
    let left = temp_path("left.wav");
    let right = temp_path("right.wav");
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

    let _ = fs::remove_file(left);
    let _ = fs::remove_file(right);
}
