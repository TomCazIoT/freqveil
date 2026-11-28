use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;

use clap::{ArgGroup, Parser, Subcommand};
use zeroize::Zeroizing;

use freqveil::analysis::compare_audio;
use freqveil::audio::PcmAudio;
use freqveil::pipeline::{self, PipelineError, BLOCK_SIZE, TOTAL_OVERHEAD_BYTES};

use crate::output::{check_destination, CliError, PendingOutput};

/// Maximum password length accepted on standard input, in bytes.
const MAX_PASSWORD_BYTES: u64 = 4096;

#[derive(Debug, Parser)]
#[command(
    name = "freqveil",
    about = "A command-line laboratory for audio steganography experiments",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Hide a message or file in a WAV file.
    #[command(group(
        ArgGroup::new("data")
            .required(true)
            .args(["message", "file", "message_stdin"])
    ))]
    Encode {
        /// WAV PCM file to hide the data in.
        #[arg(short, long)]
        input: PathBuf,
        /// Stego WAV file to create.
        #[arg(short, long)]
        output: PathBuf,
        /// Text to hide. Visible to other local users (`ps`) and kept in the
        /// shell history: prefer --message-stdin or --file for secrets.
        #[arg(long)]
        message: Option<String>,
        /// File whose bytes are hidden.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Read the data to hide from standard input, byte for byte (a
        /// trailing newline is kept). Requires --password-prompt.
        #[arg(long, conflicts_with = "password_stdin")]
        message_stdin: bool,
        /// Ask for the password on the terminal, twice for confirmation.
        #[arg(long)]
        password_prompt: bool,
        /// Read the password from standard input (trailing newlines are removed).
        #[arg(long)]
        password_stdin: bool,
        /// Replace the output file if it already exists.
        #[arg(long)]
        force: bool,
    },
    /// Compare two WAV files (MSE, SNR, level difference, maximum error).
    Compare {
        /// Reference WAV file.
        #[arg(long)]
        original: PathBuf,
        /// WAV file to compare with the reference (same format).
        #[arg(long)]
        modified: PathBuf,
    },
    /// Analyze the steganographic capacity of a WAV file.
    Analyze {
        /// WAV PCM file to analyze.
        #[arg(short, long)]
        input: PathBuf,
    },
    /// Extract hidden data from a WAV file.
    Decode {
        /// Stego WAV file produced by `freqveil encode`.
        #[arg(short, long)]
        input: PathBuf,
        /// File to write the extracted data to (created with mode 0600 on Unix).
        #[arg(short, long)]
        output: PathBuf,
        /// Ask for the password on the terminal.
        #[arg(long)]
        password_prompt: bool,
        /// Read the password from standard input (trailing newlines are removed).
        #[arg(long)]
        password_stdin: bool,
        /// Replace the output file if it already exists.
        #[arg(long)]
        force: bool,
    },
}

pub fn run() {
    if let Err(error) = run_app() {
        eprintln!("error: {error}");
        process::exit(1);
    }
}

fn run_app() -> Result<(), CliError> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Encode {
            input,
            output,
            message,
            file,
            message_stdin,
            password_prompt,
            password_stdin,
            force,
        } => {
            let source = match (message, file, message_stdin) {
                (Some(text), None, false) => DataSource::Message(Zeroizing::new(text)),
                (None, Some(path), false) => DataSource::File(path),
                (None, None, true) => DataSource::Stdin,
                // clap's "data" group guarantees exactly one source.
                _ => {
                    return Err(
                        "exactly one of --message, --file or --message-stdin is required".into(),
                    )
                }
            };
            encode(
                &input,
                &output,
                &source,
                password_prompt,
                password_stdin,
                force,
            )
        }
        Commands::Compare { original, modified } => compare(&original, &modified),
        Commands::Analyze { input } => analyze(&input),
        Commands::Decode {
            input,
            output,
            password_prompt,
            password_stdin,
            force,
        } => decode(&input, &output, password_prompt, password_stdin, force),
    }
}

/// Where `encode` takes the data to hide from.
enum DataSource {
    Message(Zeroizing<String>),
    File(PathBuf),
    Stdin,
}

fn encode(
    input: &Path,
    output: &Path,
    source: &DataSource,
    password_prompt: bool,
    password_stdin: bool,
    force: bool,
) -> Result<(), CliError> {
    check_password_flags(password_prompt, password_stdin)?;
    let audio = PcmAudio::read_wav(input)?;
    let capacity = pipeline::capacity(&audio)?;

    // Check the size before reading the data, asking for the password or
    // running Argon2: an oversized payload fails fast and cheaply.
    match source {
        DataSource::Message(text) => ensure_fits(text.len() as u64, capacity.max_user_bytes)?,
        DataSource::File(path) => ensure_fits(
            fs::metadata(path)
                .map_err(|error| format!("cannot read '{}': {error}", path.display()))?
                .len(),
            capacity.max_user_bytes,
        )?,
        DataSource::Stdin => {}
    }
    check_destination(input, output, force)?;

    let data = match source {
        DataSource::Message(text) => Zeroizing::new(text.as_bytes().to_vec()),
        DataSource::File(path) => Zeroizing::new(
            fs::read(path).map_err(|error| format!("cannot read '{}': {error}", path.display()))?,
        ),
        DataSource::Stdin => read_bounded(io::stdin().lock(), capacity.max_user_bytes)?
            .ok_or_else(|| {
                format!(
                    "data on standard input is larger than the {} bytes this audio file can \
                     hold (run `freqveil analyze` for details)",
                    capacity.max_user_bytes
                )
            })?,
    };
    ensure_fits(data.len() as u64, capacity.max_user_bytes)?;

    let password = read_password(password_prompt, password_stdin, Confirm::Yes)?;
    let encoded = pipeline::encode(&audio, &data, password.as_bytes()).map_err(|error| {
        let message = format!("{error}; no output was written");
        CliError::from(message)
    })?;

    let pending = PendingOutput::new(output)?;
    encoded.audio.write_wav(pending.temp_path())?;
    pending.commit(force)?;

    eprintln!(
        "algorithm: BlockDct QIM, format v2 (per-channel blocks, N={BLOCK_SIZE}, Q={})",
        capacity.step
    );
    eprintln!(
        "encoded {} bytes of user data ({} embedded bits, {} available) into {}",
        data.len(),
        encoded.embedded_bits,
        capacity.coefficient_bits,
        output.display()
    );
    if encoded.clipped > 0 {
        eprintln!(
            "warning: {} sample(s) were clipped to the PCM range",
            encoded.clipped
        );
    }
    eprintln!("verified: payload extracted from the written PCM samples");
    Ok(())
}

fn ensure_fits(data_len: u64, max_user_bytes: usize) -> Result<(), CliError> {
    if data_len > max_user_bytes as u64 {
        return Err(format!(
            "payload is {data_len} bytes but this audio file can hold at most {max_user_bytes} \
             bytes of user data (run `freqveil analyze` for details)"
        )
        .into());
    }
    Ok(())
}

fn decode(
    input: &Path,
    output: &Path,
    password_prompt: bool,
    password_stdin: bool,
    force: bool,
) -> Result<(), CliError> {
    check_password_flags(password_prompt, password_stdin)?;
    let audio = PcmAudio::read_wav(input)?;

    // Extraction is cheap: report a missing payload before asking for the
    // password or running Argon2.
    let embedded = match pipeline::extract_embedded(&audio) {
        Ok(embedded) => embedded,
        Err(PipelineError::NoPayload) => {
            return Err(format!(
                "no freqveil payload found in '{}': the file was not produced by \
                 `freqveil encode`, or it was modified (resampled, re-encoded, trimmed...)",
                input.display()
            )
            .into());
        }
        Err(error) => return Err(error.into()),
    };
    check_destination(input, output, force)?;

    let password = read_password(password_prompt, password_stdin, Confirm::No)?;
    let data = Zeroizing::new(embedded.decrypt(password.as_bytes())?);

    let pending = PendingOutput::new(output)?;
    {
        let mut file = pending
            .create_private()
            .map_err(|error| format!("cannot create temporary output: {error}"))?;
        file.write_all(&data)
            .and_then(|()| file.sync_all())
            .map_err(|error| format!("cannot write extracted data: {error}"))?;
    }
    pending.commit(force)?;

    eprintln!(
        "decoded {} bytes (format v{}) to {}",
        data.len(),
        embedded.format_version(),
        output.display()
    );
    Ok(())
}

fn analyze(input: &Path) -> Result<(), CliError> {
    let audio = PcmAudio::read_wav(input)?;
    let capacity = pipeline::capacity(&audio)?;
    let usable_bits = capacity.coefficient_bits;
    let usable_bytes = usable_bits / 8;

    println!("input: {}", input.display());
    println!(
        "format: WAV PCM, {} channel(s), {} Hz, {} bits",
        audio.channels(),
        audio.sample_rate(),
        audio.bits_per_sample()
    );
    println!("duration: {:.3} s", audio.duration_seconds());
    println!("samples: {}", audio.samples().len());
    println!();
    println!(
        "algorithm: BlockDct QIM, format v2 (per-channel rectangular blocks, N={BLOCK_SIZE}, Q={})",
        capacity.step
    );
    println!(
        "complete blocks: {} per channel x {} channel(s)",
        capacity.blocks_per_channel, capacity.channels
    );
    println!("usable coefficients: {}", usable_bits);
    println!();
    println!(
        "gross capacity: {} bits ({} bytes)",
        usable_bits, usable_bytes
    );
    println!(
        "frame overhead (FVTP v2): {} bytes",
        capacity.frame_overhead_bytes
    );
    println!(
        "crypto container overhead (FVCR): {} bytes",
        capacity.crypto_overhead_bytes
    );
    println!("total overhead: {TOTAL_OVERHEAD_BYTES} bytes");
    println!(
        "net user data: {} bytes ({:.2} KiB)",
        capacity.max_user_bytes,
        capacity.max_user_bytes as f64 / 1024.0
    );
    println!();
    println!("theoretical capacity: {} bytes", usable_bytes);
    println!(
        "practical capacity: {} bytes (not measured; equal to net capacity under the hypotheses below)",
        capacity.max_user_bytes
    );
    println!();
    println!(
        "hypotheses: one bit per AC coefficient of complete blocks; Q relative to full scale \
         (2^-11, minimum 16); lossless PCM channel; no redundancy or error correction; \
         clipping may still reject an encode."
    );
    Ok(())
}

fn compare(original_path: &Path, modified_path: &Path) -> Result<(), CliError> {
    let original = PcmAudio::read_wav(original_path)?;
    let modified = PcmAudio::read_wav(modified_path)?;
    let comparison = compare_audio(&original, &modified)?;

    println!("original: {}", original_path.display());
    println!("modified: {}", modified_path.display());
    println!(
        "format: {} channel(s), {} Hz, {} bits",
        original.channels(),
        original.sample_rate(),
        original.bits_per_sample()
    );
    println!(
        "duration: original {:.6} s, modified {:.6} s",
        comparison.original_duration_seconds, comparison.modified_duration_seconds
    );
    println!(
        "alignment: {} of {} original samples compared",
        comparison.compared_samples, comparison.original_samples
    );
    if comparison.original_samples != comparison.modified_samples {
        println!("warning: input lengths differ; metrics use the common prefix");
    }
    println!("RMS original: {:.6}", comparison.original_rms);
    println!("RMS modified: {:.6}", comparison.modified_rms);
    println!("level difference: {:.6} dB", comparison.level_difference_db);
    println!("MSE: {:.6}", comparison.mse);
    if comparison.snr_db.is_infinite() {
        println!("SNR: inf dB");
    } else {
        println!("SNR: {:.6} dB", comparison.snr_db);
    }
    println!("max absolute error: {:.6}", comparison.max_absolute_error);
    println!();
    println!("definitions:");
    println!("  MSE = mean((modified - original)^2)");
    println!("  SNR = 10 * log10(sum(original^2) / sum((modified - original)^2))");
    println!("  level difference = 20 * log10(RMS(modified) / RMS(original))");
    println!("limits: MSE and SNR measure sample error, not perceived audio quality.");
    Ok(())
}

/// Whether an interactive password must be typed twice.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm {
    Yes,
    No,
}

/// Validates the password flags before any expensive work.
fn check_password_flags(prompt: bool, from_stdin: bool) -> Result<(), CliError> {
    match (prompt, from_stdin) {
        (true, true) => Err("use either --password-prompt or --password-stdin, not both".into()),
        (false, false) => Err("one of --password-prompt or --password-stdin is required".into()),
        _ => Ok(()),
    }
}

fn read_password(
    prompt: bool,
    from_stdin: bool,
    confirm: Confirm,
) -> Result<Zeroizing<String>, CliError> {
    check_password_flags(prompt, from_stdin)?;
    if prompt {
        let password = Zeroizing::new(rpassword::prompt_password("Password: ")?);
        if confirm == Confirm::Yes {
            let again = Zeroizing::new(rpassword::prompt_password("Confirm password: ")?);
            ensure_same_password(&password, &again)?;
        }
        Ok(password)
    } else {
        let bytes = read_bounded(io::stdin().lock(), MAX_PASSWORD_BYTES as usize)?
            .ok_or_else(|| format!("password on stdin exceeds {MAX_PASSWORD_BYTES} bytes"))?;
        let text =
            std::str::from_utf8(&bytes).map_err(|_| "password on stdin is not valid UTF-8")?;
        let mut password = Zeroizing::new(text.to_owned());
        strip_line_ending(&mut password);
        Ok(password)
    }
}

/// A typo in an encode password would make the data unrecoverable, so the
/// interactive password is typed twice.
fn ensure_same_password(first: &str, second: &str) -> Result<(), CliError> {
    if first != second {
        return Err("passwords do not match; nothing was written".into());
    }
    Ok(())
}

/// Removes trailing `\n` characters, then trailing `\r` characters, in place
/// so that the secret is not copied. These are the semantics of format v1/v2
/// releases: changing them would make existing passwords fail.
fn strip_line_ending(text: &mut String) {
    while text.ends_with('\n') {
        text.pop();
    }
    while text.ends_with('\r') {
        text.pop();
    }
}

/// Reads at most `limit` bytes. Returns `None`, instead of truncating, when
/// the input is longer.
fn read_bounded(reader: impl Read, limit: usize) -> Result<Option<Zeroizing<Vec<u8>>>, CliError> {
    let mut buffer = Zeroizing::new(Vec::new());
    let limit_plus_one = (limit as u64).saturating_add(1);
    reader
        .take(limit_plus_one)
        .read_to_end(&mut buffer)
        .map_err(|error| format!("cannot read standard input: {error}"))?;
    if buffer.len() > limit {
        return Ok(None);
    }
    Ok(Some(buffer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_bounded_accepts_the_limit_and_rejects_more() {
        let exact = read_bounded(&b"abcd"[..], 4)
            .expect("read succeeds")
            .expect("4 bytes fit");
        assert_eq!(exact.as_slice(), b"abcd");
        let empty = read_bounded(&b""[..], 0)
            .expect("read succeeds")
            .expect("empty fits");
        assert!(empty.is_empty());
        assert!(read_bounded(&b"abcde"[..], 4)
            .expect("read succeeds")
            .is_none());
        assert!(read_bounded(&b"a"[..], 0).expect("read succeeds").is_none());
    }

    #[test]
    fn trailing_newlines_are_stripped_as_before() {
        for (input, expected) in [
            ("secret\n", "secret"),
            ("secret\r\n", "secret"),
            ("secret\n\n", "secret"),
            ("secret\r", "secret"),
            ("secret\n\r", "secret\n"),
            ("secret", "secret"),
            ("sec\rret", "sec\rret"),
            ("", ""),
        ] {
            let mut text = input.to_string();
            strip_line_ending(&mut text);
            assert_eq!(text, expected, "input {input:?}");
        }
    }

    #[test]
    fn mismatched_confirmation_is_rejected() {
        assert!(ensure_same_password("hunter2", "hunter2").is_ok());
        let error = ensure_same_password("hunter2", "hunter3").expect_err("mismatch");
        assert!(error.to_string().contains("do not match"));
    }

    #[test]
    fn password_flags_must_be_exclusive_and_present() {
        assert!(check_password_flags(true, false).is_ok());
        assert!(check_password_flags(false, true).is_ok());
        assert!(check_password_flags(true, true).is_err());
        assert!(check_password_flags(false, false).is_err());
    }
}
