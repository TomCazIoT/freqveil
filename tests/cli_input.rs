//! CLI tests for the data and password sources of `encode`.
//!
//! `--message-stdin` needs `--password-prompt`, which reads the terminal.
//! Tests have no terminal, so they check everything that happens before the
//! prompt; the full round trip is checked manually (see CONTRIBUTING.md).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use hound::{SampleFormat, WavSpec, WavWriter};

fn write_wav(path: &Path, samples: usize) {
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

fn run(args: &[&str], stdin: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_freqveil"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("command should spawn");
    {
        let mut input = child.stdin.take().expect("stdin should be available");
        // The process may exit before reading everything: ignore broken pipes.
        let _ = input.write_all(stdin);
    }
    child.wait_with_output().expect("command should finish")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn message_stdin_conflicts_with_password_stdin() {
    let dir = tempfile::tempdir().expect("temp dir should be created");
    let input = dir.path().join("input.wav");
    let secret = dir.path().join("secret.wav");
    write_wav(&input, 4096);

    let output = run(
        &[
            "encode",
            "-i",
            input.to_str().unwrap(),
            "-o",
            secret.to_str().unwrap(),
            "--message-stdin",
            "--password-stdin",
        ],
        b"data",
    );
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stderr(&output).contains("cannot be used with"));
    assert!(!secret.exists());
}

#[test]
fn encode_requires_exactly_one_data_source() {
    let dir = tempfile::tempdir().expect("temp dir should be created");
    let input = dir.path().join("input.wav");
    let secret = dir.path().join("secret.wav");
    let payload = dir.path().join("payload.bin");
    write_wav(&input, 4096);
    std::fs::write(&payload, b"x").expect("payload should be written");
    let base = [
        "encode",
        "-i",
        input.to_str().unwrap(),
        "-o",
        secret.to_str().unwrap(),
        "--password-stdin",
    ];

    let none = run(&base, b"password\n");
    assert_eq!(none.status.code(), Some(2), "{}", stderr(&none));

    let mut both = base.to_vec();
    both.extend(["--message", "hi", "--file", payload.to_str().unwrap()]);
    let both = run(&both, b"password\n");
    assert_eq!(both.status.code(), Some(2), "{}", stderr(&both));
    assert!(!secret.exists());
}

#[test]
fn oversized_stdin_is_rejected_before_the_password_prompt() {
    let dir = tempfile::tempdir().expect("temp dir should be created");
    let input = dir.path().join("input.wav");
    let secret = dir.path().join("secret.wav");
    write_wav(&input, 4096);

    // 4096 mono samples hold far less than 64 KiB.
    let data = vec![0x5a_u8; 64 * 1024];
    let output = run(
        &[
            "encode",
            "-i",
            input.to_str().unwrap(),
            "-o",
            secret.to_str().unwrap(),
            "--message-stdin",
            "--password-prompt",
        ],
        &data,
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let message = stderr(&output);
    assert!(message.contains("larger than the"), "{message}");
    assert!(!message.contains("Password"), "{message}");
    assert!(!secret.exists());
}

#[test]
fn password_flags_are_checked_before_reading_stdin() {
    let dir = tempfile::tempdir().expect("temp dir should be created");
    let input = dir.path().join("input.wav");
    let secret = dir.path().join("secret.wav");
    write_wav(&input, 4096);

    let output = run(
        &[
            "encode",
            "-i",
            input.to_str().unwrap(),
            "-o",
            secret.to_str().unwrap(),
            "--message-stdin",
        ],
        b"data",
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(stderr(&output).contains("--password-prompt"));
    assert!(!secret.exists());
}
