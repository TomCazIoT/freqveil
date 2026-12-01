use std::io::{self, ErrorKind, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use hound::{SampleFormat, WavSpec, WavWriter};

fn write_test_wav(path: &PathBuf, samples: usize) {
    let spec = WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).expect("test WAV should be created");
    for n in 0..samples {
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
        match write_password(stdin, password) {
            Ok(()) => {}
            // The command may fail before reading standard input and close
            // the pipe first. That is a legitimate outcome; the caller checks
            // the exit status.
            Err(error) if error.kind() == ErrorKind::BrokenPipe => {}
            Err(error) => panic!("password should be written: {error}"),
        }
    }
    child.wait_with_output().expect("command should finish")
}

fn write_password(stdin: &mut impl Write, password: &str) -> io::Result<()> {
    stdin.write_all(password.as_bytes())?;
    stdin.write_all(b"\n")
}

#[test]
fn analyze_reports_capacity_and_encode_respects_it() {
    let dir = tempfile::tempdir().expect("temp dir should be created");
    let input = dir.path().join("input.wav");
    let secret = dir.path().join("secret.wav");
    write_test_wav(&input, 4096);

    let mut analyze = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    analyze.args(["analyze", "--input", input.to_str().unwrap()]);
    let analyze_output = analyze.output().expect("analyze should run");
    assert!(analyze_output.status.success(), "{:?}", analyze_output);
    let stdout = String::from_utf8_lossy(&analyze_output.stdout);
    assert!(stdout.contains("net user data: 412 bytes"), "{}", stdout);

    let message = "a".repeat(412);
    let mut encode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    encode.args([
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        secret.to_str().unwrap(),
        "--message",
        &message,
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "pass");
    assert!(encode_output.status.success(), "{:?}", encode_output);
    assert!(secret.exists());

    let too_long = "a".repeat(413);
    let overflow_output = dir.path().join("overflow.wav");
    let mut encode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    encode.args([
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        overflow_output.to_str().unwrap(),
        "--message",
        &too_long,
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "pass");
    assert!(!encode_output.status.success(), "{:?}", encode_output);
    assert!(!overflow_output.exists());
}
