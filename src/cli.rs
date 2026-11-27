use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process;

use clap::{Parser, Subcommand};

use freqveil::analysis::compare_audio;
use freqveil::audio::PcmAudio;
use freqveil::crypto;
use freqveil::dsp::{BlockDct, BlockDctConfig};
use freqveil::steganography::{
    embed, embedding_capacity, extract, PayloadAlgorithm, PayloadCapacity, TestPayload,
    QUANTIZATION_STEP,
};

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

fn run_app() -> Result<(), Box<dyn std::error::Error>> {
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
) -> Result<(), Box<dyn std::error::Error>> {
    let data = match (message, file) {
        (Some(text), None) => text.as_bytes().to_vec(),
        (None, Some(path)) => fs::read(path)?,
        (Some(_), Some(_)) => return Err("use either --message or --file, not both".into()),
        (None, None) => return Err("one of --message or --file is required".into()),
    };

    let password = read_password(password_prompt, password_stdin)?;
    if password.is_empty() {
        return Err("password must not be empty".into());
    }

    let audio = PcmAudio::read_wav(input)?;
    let samples = audio.to_f64_samples();
    let config = BlockDctConfig::rectangular(64)?;

    let inner_payload = TestPayload::new(PayloadAlgorithm::BlockDct, data)?;
    let inner_bytes = inner_payload.encode()?;
    let container = crypto::encrypt(&inner_bytes, password.as_bytes())?;
    let outer_payload = TestPayload::new(PayloadAlgorithm::BlockDct, container)?;

    let capacity = embedding_capacity(&samples, config)?;
    if !capacity.can_hold(outer_payload.data().len()) {
        let needed =
            PayloadCapacity::required_bits(outer_payload.data().len()).unwrap_or(usize::MAX);
        return Err(format!(
            "payload requires {} coefficient bits but only {} are available",
            needed,
            capacity.coefficient_bits()
        )
        .into());
    }

    if output.exists() && !force {
        return Err(format!("refusing to overwrite existing file '{}'", output.display()).into());
    }
    if force && output.exists() {
        fs::remove_file(output)?;
    }

    let stego_samples = embed(&samples, &outer_payload, config, QUANTIZATION_STEP)?;
    let stego_audio = PcmAudio::from_f64_samples(
        audio.channels(),
        audio.sample_rate(),
        audio.bits_per_sample(),
        &stego_samples,
    )?;
    stego_audio.write_wav(output)?;

    eprintln!(
        "encoded {} bytes ({} bits) into {}",
        outer_payload.data().len(),
        outer_payload.encoded_len() * 8,
        output.display()
    );
    Ok(())
}

fn decode(
    input: &Path,
    output: &Path,
    password_prompt: bool,
    password_stdin: bool,
    force: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let password = read_password(password_prompt, password_stdin)?;
    if password.is_empty() {
        return Err("password must not be empty".into());
    }

    let audio = PcmAudio::read_wav(input)?;
    let samples = audio.to_f64_samples();
    let config = BlockDctConfig::rectangular(64)?;

    let outer_payload = extract(&samples, config, QUANTIZATION_STEP)?;
    let inner_bytes = crypto::decrypt(outer_payload.data(), password.as_bytes())?;
    let inner_payload = TestPayload::decode(&inner_bytes)?;

    if output.exists() && !force {
        return Err(format!("refusing to overwrite existing file '{}'", output.display()).into());
    }
    if force && output.exists() {
        fs::remove_file(output)?;
    }
    fs::write(output, inner_payload.data())?;

    eprintln!(
        "decoded {} bytes to {}",
        inner_payload.data().len(),
        output.display()
    );
    Ok(())
}

fn analyze(input: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let audio = PcmAudio::read_wav(input)?;
    let samples = audio.to_f64_samples();
    let config = BlockDctConfig::rectangular(64)?;
    let capacity = embedding_capacity(&samples, config)?;
    let transform = BlockDct::new(config)?;
    let blocks = transform.block_count_for(samples.len());

    let usable_bits = capacity.coefficient_bits();
    let usable_bytes = usable_bits / 8;
    let outer_capacity_bytes = capacity.payload_bytes();
    let crypto_overhead = 72usize;
    let inner_overhead = 16usize;
    let max_container_bytes = outer_capacity_bytes;
    let max_inner_encoded_bytes = max_container_bytes.saturating_sub(crypto_overhead);
    let max_user_data_bytes = max_inner_encoded_bytes.saturating_sub(inner_overhead);

    println!("input: {}", input.display());
    println!(
        "format: WAV PCM, {} channel(s), {} Hz, {} bits",
        audio.channels(),
        audio.sample_rate(),
        audio.bits_per_sample()
    );
    println!("duration: {:.3} s", audio.duration_seconds());
    println!("samples: {}", samples.len());
    println!();
    println!("algorithm: BlockDct (rectangular blocks, N=64, Q=16)");
    println!("blocks: {}", blocks);
    println!("usable coefficients: {}", usable_bits);
    println!();
    println!(
        "gross capacity: {} bits ({} bytes)",
        usable_bits, usable_bytes
    );
    println!("steganography format overhead: 16 bytes");
    println!("crypto overhead: 72 bytes");
    println!("payload format overhead: 16 bytes");
    println!(
        "net user data: {} bytes ({:.2} KiB)",
        max_user_data_bytes,
        max_user_data_bytes as f64 / 1024.0
    );
    println!();
    println!("theoretical capacity: {} bytes", usable_bytes);
    println!("practical capacity: {} bytes", max_user_data_bytes);
    println!();
    println!(
        "hypotheses: one bit per AC coefficient; Q=16; no quality or robustness reduction; \
         no redundancy or error correction."
    );
    Ok(())
}

fn compare(original_path: &Path, modified_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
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

fn read_password(prompt: bool, from_stdin: bool) -> Result<String, Box<dyn std::error::Error>> {
    if prompt && from_stdin {
        return Err("use either --password-prompt or --password-stdin, not both".into());
    }
    if prompt {
        Ok(rpassword::prompt_password("Password: ")?)
    } else if from_stdin {
        let mut input = String::new();
        io::stdin().read_to_string(&mut input)?;
        Ok(input
            .trim_end_matches('\n')
            .trim_end_matches('\r')
            .to_string())
    } else {
        Err("one of --password-prompt or --password-stdin is required".into())
    }
}
