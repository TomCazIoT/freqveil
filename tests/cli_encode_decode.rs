use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use hound::{SampleFormat, WavSpec, WavWriter};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("freqveil-cli-{}-{id}-{name}", std::process::id()))
}

fn write_test_wav(path: &PathBuf) {
    let spec = WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).expect("test WAV should be created");
    for n in 0..4096 {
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
fn encode_and_decode_round_trip_a_message() {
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
        "hello freqveil",
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "pass123");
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
    let decode_output = run_with_password(&mut decode, "pass123");
    assert!(decode_output.status.success(), "{:?}", decode_output);
    assert_eq!(fs::read_to_string(&output).unwrap(), "hello freqveil");

    let _ = fs::remove_file(input);
    let _ = fs::remove_file(secret);
    let _ = fs::remove_file(output);
}

#[test]
fn encode_and_decode_round_trip_a_binary_file() {
    let input = temp_path("input.wav");
    let secret = temp_path("secret.wav");
    let payload = temp_path("payload.bin");
    let output = temp_path("decoded.bin");
    write_test_wav(&input);
    fs::write(&payload, [0u8, 1, 2, 255, 0, 7, 9]).unwrap();

    let mut encode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    encode.args([
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        secret.to_str().unwrap(),
        "--file",
        payload.to_str().unwrap(),
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "pass123");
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
    let decode_output = run_with_password(&mut decode, "pass123");
    assert!(decode_output.status.success(), "{:?}", decode_output);
    assert_eq!(fs::read(&output).unwrap(), fs::read(&payload).unwrap());

    let _ = fs::remove_file(input);
    let _ = fs::remove_file(secret);
    let _ = fs::remove_file(payload);
    let _ = fs::remove_file(output);
}

#[test]
fn wrong_password_does_not_create_output() {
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
        "hello",
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "pass123");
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
    let decode_output = run_with_password(&mut decode, "wrong");
    assert!(!decode_output.status.success(), "{:?}", decode_output);
    assert!(!output.exists());

    let _ = fs::remove_file(input);
    let _ = fs::remove_file(secret);
    let _ = fs::remove_file(output);
}

#[test]
fn insufficient_capacity_fails_before_writing_output() {
    let input = temp_path("input.wav");
    let secret = temp_path("secret.wav");
    // A single sample cannot hold any payload.
    let spec = WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(&input, spec).expect("test WAV should be created");
    writer
        .write_sample(1000i16)
        .expect("sample should be written");
    writer.finalize().expect("WAV should be finalized");

    let mut encode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    encode.args([
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        secret.to_str().unwrap(),
        "--message",
        "hello",
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "pass");
    assert!(!encode_output.status.success(), "{:?}", encode_output);
    assert!(!secret.exists());

    let _ = fs::remove_file(input);
    let _ = fs::remove_file(secret);
}

#[test]
fn overwrite_requires_force() {
    let input = temp_path("input.wav");
    let secret = temp_path("secret.wav");
    write_test_wav(&input);
    fs::write(&secret, b"existing").unwrap();

    let mut encode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    encode.args([
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        secret.to_str().unwrap(),
        "--message",
        "hello",
        "--password-stdin",
    ]);
    let encode_output = run_with_password(&mut encode, "pass");
    assert!(!encode_output.status.success(), "{:?}", encode_output);
    assert_eq!(fs::read(&secret).unwrap(), b"existing");

    let mut encode = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    encode.args([
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        secret.to_str().unwrap(),
        "--message",
        "hello",
        "--password-stdin",
        "--force",
    ]);
    let encode_output = run_with_password(&mut encode, "pass");
    assert!(encode_output.status.success(), "{:?}", encode_output);

    let _ = fs::remove_file(input);
    let _ = fs::remove_file(secret);
}
