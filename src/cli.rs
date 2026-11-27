use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process;

use clap::{Parser, Subcommand};

use freqveil::audio::PcmAudio;
use freqveil::crypto;
use freqveil::dsp::BlockDctConfig;
use freqveil::steganography::{
    embed, embedding_capacity, extract, PayloadAlgorithm, PayloadCapacity, TestPayload,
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

    let stego_samples = embed(&samples, &outer_payload, config)?;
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

    let outer_payload = extract(&samples, config)?;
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
