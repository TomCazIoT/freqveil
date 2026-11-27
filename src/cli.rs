use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;

use clap::{Parser, Subcommand};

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
    Encode {
        #[arg(short, long)]
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, conflicts_with = "file")]
        message: Option<String>,
        #[arg(long, conflicts_with = "message")]
        file: Option<PathBuf>,
        #[arg(long)]
        password_prompt: bool,
        #[arg(long)]
        password_stdin: bool,
        #[arg(long)]
        force: bool,
    },
    /// Compare two WAV files.
    Compare {
        #[arg(long)]
        original: PathBuf,
        #[arg(long)]
        modified: PathBuf,
    },
    /// Analyze the steganographic capacity of a WAV file.
    Analyze {
        #[arg(short, long)]
        input: PathBuf,
    },
    /// Extract hidden data from a WAV file.
    Decode {
        #[arg(short, long)]
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        password_prompt: bool,
        #[arg(long)]
        password_stdin: bool,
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
            password_prompt,
            password_stdin,
            force,
        } => encode(
            &input,
            &output,
            message.as_deref(),
            file.as_deref(),
            password_prompt,
            password_stdin,
            force,
        ),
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

fn encode(
    input: &Path,
    output: &Path,
    message: Option<&str>,
    file: Option<&Path>,
    password_prompt: bool,
    password_stdin: bool,
    force: bool,
) -> Result<(), CliError> {
    if message.is_some() == file.is_some() {
        return Err("exactly one of --message or --file is required".into());
    }

    let audio = PcmAudio::read_wav(input)?;
    let capacity = pipeline::capacity(&audio)?;

    // Check the size before reading the file, asking for the password or
    // running Argon2: an oversized payload fails fast and cheaply.
    let declared_len = match (message, file) {
        (Some(text), _) => text.len() as u64,
        (_, Some(path)) => fs::metadata(path)
            .map_err(|error| format!("cannot read '{}': {error}", path.display()))?
            .len(),
        _ => 0,
    };
    ensure_fits(declared_len, capacity.max_user_bytes)?;
    check_destination(input, output, force)?;

    let data = match (message, file) {
        (Some(text), _) => text.as_bytes().to_vec(),
        (_, Some(path)) => {
            fs::read(path).map_err(|error| format!("cannot read '{}': {error}", path.display()))?
        }
        _ => Vec::new(),
    };
    ensure_fits(data.len() as u64, capacity.max_user_bytes)?;

    let password = read_password(password_prompt, password_stdin)?;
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

    let password = read_password(password_prompt, password_stdin)?;
    let data = embedded.decrypt(password.as_bytes())?;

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

fn read_password(prompt: bool, from_stdin: bool) -> Result<String, CliError> {
    if prompt && from_stdin {
        return Err("use either --password-prompt or --password-stdin, not both".into());
    }
    if prompt {
        Ok(rpassword::prompt_password("Password: ")?)
    } else if from_stdin {
        let mut input = String::new();
        io::stdin()
            .take(MAX_PASSWORD_BYTES + 1)
            .read_to_string(&mut input)?;
        if input.len() as u64 > MAX_PASSWORD_BYTES {
            return Err(format!("password on stdin exceeds {MAX_PASSWORD_BYTES} bytes").into());
        }
        Ok(input
            .trim_end_matches('\n')
            .trim_end_matches('\r')
            .to_string())
    } else {
        Err("one of --password-prompt or --password-stdin is required".into())
    }
}
