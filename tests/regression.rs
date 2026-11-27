use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use hound::{SampleFormat, WavSpec, WavWriter};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "freqveil-regression-{}-{id}-{name}",
        std::process::id()
    ))
}

fn write_test_wav(path: &PathBuf) {
    let spec = WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).expect("test WAV should be created");
    for n in 0..8192 {
        let value = (n as f64 * 0.1).sin() * 1000.0;
        writer
            .write_sample(value.round() as i16)
            .expect("sample should be written");
    }
    writer.finalize().expect("WAV should be finalized");
}

fn run_with_password(command: &mut Command, password: &str) -> std::process::Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("command should spawn");
    {
        let stdin = child.stdin.as_mut().expect("stdin should be available");
        stdin
            .write_all(password.as_bytes())
            .expect("password should be written");
        stdin.write_all(b"\n").expect("newline should be written");
    }
    child.wait_with_output().expect("command should finish")
}

#[test]
fn version_1_round_trips_a_known_message() {
    let input = temp_path("input.wav");
    let secret = temp_path("secret.wav");
    let output = temp_path("output.txt");
    write_test_wav(&input);

    let mut encode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    encode.args([
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        secret.to_str().unwrap(),
        "--message",
        "freqveil 1.0 regression",
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "regression-password");
    assert!(encode_output.status.success(), "{:?}", encode_output);

    let mut decode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    decode.args([
        "decode",
        "--input",
        secret.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
        "--password-stdin",
    ]);
    let decode_output = run_with_password(&mut decode, "regression-password");
    assert!(decode_output.status.success(), "{:?}", decode_output);
    assert_eq!(
        fs::read_to_string(&output).unwrap(),
        "freqveil 1.0 regression"
    );

    let _ = fs::remove_file(input);
    let _ = fs::remove_file(secret);
    let _ = fs::remove_file(output);
}

#[test]
fn analyze_reports_stable_capacity_for_a_known_input() {
    let input = temp_path("input.wav");
    write_test_wav(&input);

    let mut analyze = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    analyze.args(["analyze", "--input", input.to_str().unwrap()]);
    let output = analyze.output().expect("analyze should run");
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("net user data: 904 bytes"), "{}", stdout);

    let _ = fs::remove_file(input);
}
