//! Regression tests for the audit "lot A" fixes: capacity at the limit with a
//! partial final block, missing payload detection, safe output handling and
//! clipping.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Unique temporary directory removed on drop, even if the test panics.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("freqveil-safety-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).expect("temp dir should be created");
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_wav(path: &Path, channels: u16, bits: u16, samples: &[i32]) {
    let spec = WavSpec {
        channels,
        sample_rate: 44_100,
        bits_per_sample: bits,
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

fn sine(length: usize, amplitude: f64) -> Vec<i32> {
    (0..length)
        .map(|n| ((n as f64 * 0.1).sin() * amplitude).round() as i32)
        .collect()
}

fn run(args: &[&str], password: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_freqveil"));
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("command should spawn");
    {
        let stdin = child.stdin.as_mut().expect("stdin should be available");
        if let Some(password) = password {
            // The process may exit before reading stdin; ignore broken pipes.
            let _ = stdin.write_all(password.as_bytes());
            let _ = stdin.write_all(b"\n");
        }
    }
    child.wait_with_output().expect("command should finish")
}

fn encode(input: &Path, output: &Path, message: &str, extra: &[&str]) -> Output {
    let mut args = vec![
        "encode",
        "--input",
        input.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
        "--message",
        message,
        "--password-stdin",
    ];
    args.extend_from_slice(extra);
    run(&args, Some("pw"))
}

fn decode(input: &Path, output: &Path, password: &str) -> Output {
    run(
        &[
            "decode",
            "--input",
            input.to_str().unwrap(),
            "--output",
            output.to_str().unwrap(),
            "--password-stdin",
        ],
        Some(password),
    )
}

fn net_capacity(input: &Path) -> usize {
    let output = run(&["analyze", "--input", input.to_str().unwrap()], None);
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find(|line| line.starts_with("net user data:"))
        .expect("analyze should report net user data");
    line.split_whitespace()
        .nth(3)
        .and_then(|value| value.parse().ok())
        .expect("net user data should be a number")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn announced_capacity_round_trips_when_length_is_not_a_block_multiple() {
    let dir = TempDir::new();
    let input = dir.path("input.wav");
    write_wav(&input, 1, 16, &sine(4096 + 37, 1000.0));

    let capacity = net_capacity(&input);
    assert_eq!(capacity, 412, "partial final block must not be counted");

    let message = "z".repeat(capacity);
    let secret = dir.path("secret.wav");
    let output = encode(&input, &secret, &message, &[]);
    assert!(output.status.success(), "{output:?}");

    let extracted = dir.path("extracted.txt");
    let output = decode(&secret, &extracted, "pw");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read_to_string(&extracted).unwrap(), message);

    let too_long = "z".repeat(capacity + 1);
    let rejected = dir.path("rejected.wav");
    let output = encode(&input, &rejected, &too_long, &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("at most 412 bytes"), "{output:?}");
    assert!(!rejected.exists());
}

#[test]
fn decoding_a_plain_wav_reports_a_missing_payload_without_output() {
    let dir = TempDir::new();
    let input = dir.path("plain.wav");
    write_wav(&input, 1, 16, &sine(8192, 1000.0));
    let extracted = dir.path("out.bin");

    let output = decode(&input, &extracted, "pw");
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("no freqveil payload found"),
        "{output:?}"
    );
    assert!(!extracted.exists());
}

#[test]
fn force_never_overwrites_the_input_file() {
    let dir = TempDir::new();
    let input = dir.path("input.wav");
    write_wav(&input, 1, 16, &sine(8192, 1000.0));
    let original = fs::read(&input).unwrap();

    let output = encode(&input, &input, "hello", &["--force"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("is the input file"), "{output:?}");
    assert_eq!(fs::read(&input).unwrap(), original);
}

#[test]
fn full_scale_audio_fails_cleanly_and_keeps_the_existing_output() {
    let dir = TempDir::new();
    let input = dir.path("loud.wav");
    let loud: Vec<i32> = (0..8192)
        .map(|n| if (n / 7) % 2 == 0 { 32767 } else { -32768 })
        .collect();
    write_wav(&input, 1, 16, &loud);

    let existing = dir.path("existing.wav");
    fs::write(&existing, b"keep me").unwrap();

    let output = encode(&input, &existing, "hello", &["--force"]);
    assert!(!output.status.success(), "{output:?}");
    assert!(stderr(&output).contains("full scale"), "{output:?}");
    assert_eq!(fs::read(&existing).unwrap(), b"keep me");
    let leftovers = fs::read_dir(&dir.0)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .map(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
                .unwrap_or(false)
        })
        .count();
    assert_eq!(leftovers, 0, "temporary files must be removed");
}

#[test]
fn stereo_24_bit_round_trips_through_the_cli() {
    let dir = TempDir::new();
    let input = dir.path("stereo24.wav");
    let interleaved: Vec<i32> = sine(16_384, 400_000.0);
    write_wav(&input, 2, 24, &interleaved);

    let secret = dir.path("secret.wav");
    let output = encode(&input, &secret, "stereo 24-bit", &[]);
    assert!(output.status.success(), "{output:?}");

    let reader = WavReader::open(&secret).unwrap();
    assert_eq!(reader.spec().channels, 2);
    assert_eq!(reader.spec().bits_per_sample, 24);

    let extracted = dir.path("out.txt");
    let output = decode(&secret, &extracted, "pw");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read_to_string(&extracted).unwrap(), "stereo 24-bit");
}

#[test]
fn tampered_stego_file_is_rejected() {
    let dir = TempDir::new();
    let input = dir.path("input.wav");
    write_wav(&input, 1, 16, &sine(8192, 1000.0));
    let secret = dir.path("secret.wav");
    assert!(encode(&input, &secret, "hello", &[]).status.success());

    let mut reader = WavReader::open(&secret).unwrap();
    let mut samples: Vec<i32> = reader.samples::<i32>().map(|s| s.unwrap()).collect();
    // Perturb the AC content of the third block, which carries container
    // bytes. A constant offset would only change the unused DC coefficient.
    for (n, sample) in samples[128..192].iter_mut().enumerate() {
        *sample += (n as i32 % 7 - 3) * 20;
    }
    let tampered = dir.path("tampered.wav");
    write_wav(&tampered, 1, 16, &samples);

    let extracted = dir.path("out.txt");
    let output = decode(&tampered, &extracted, "pw");
    assert!(!output.status.success(), "{output:?}");
    assert!(!extracted.exists());
}

#[cfg(unix)]
#[test]
fn extracted_file_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new();
    let input = dir.path("input.wav");
    write_wav(&input, 1, 16, &sine(8192, 1000.0));
    let secret = dir.path("secret.wav");
    assert!(encode(&input, &secret, "private", &[]).status.success());

    let extracted = dir.path("out.txt");
    let output = decode(&secret, &extracted, "pw");
    assert!(output.status.success(), "{output:?}");
    let mode = fs::metadata(&extracted).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}
