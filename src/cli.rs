use clap::Parser;

#[derive(Debug, Parser)]
#[command(
    about = "A command-line laboratory for audio steganography experiments",
    version
)]
struct Cli {}

pub fn run() {
    let _ = Cli::parse();
}
