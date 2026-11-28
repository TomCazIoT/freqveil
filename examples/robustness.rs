//! Robustness measurement of the format version 2 pipeline.
//!
//! Run with `cargo run --release --example robustness` (no MP3) or
//! `cargo run --release --example robustness --features mp3`.
//! The signals are synthetic and deterministic; results are reproducible.

use freqveil::audio::PcmAudio;
use freqveil::robustness::{measure_pipeline, Transform};

const FRAMES: usize = 8192;
const SAMPLE_RATE: u32 = 48_000;
const DATA: &[u8] = b"robustness test";
const PASSWORD: &[u8] = b"robustness-password";

fn mono_signal() -> Result<PcmAudio, Box<dyn std::error::Error>> {
    let samples: Vec<f64> = (0..FRAMES)
        .map(|n| {
            let n = n as f64;
            1000.0 * (0.071 * n).sin() + 250.0 * (0.193 * n).cos()
        })
        .collect();
    Ok(PcmAudio::from_f64_samples(1, SAMPLE_RATE, 16, &samples)?)
}

/// Left and right differ (frequency, phase and level), so a mono down-mix
/// really changes the signal.
fn stereo_signal() -> Result<PcmAudio, Box<dyn std::error::Error>> {
    let mut samples = Vec::with_capacity(FRAMES * 2);
    for n in 0..FRAMES {
        let n = n as f64;
        samples.push(1000.0 * (0.071 * n).sin() + 250.0 * (0.193 * n).cos());
        samples.push(800.0 * (0.053 * n + 1.0).sin() + 300.0 * (0.231 * n).cos());
    }
    Ok(PcmAudio::from_f64_samples(2, SAMPLE_RATE, 16, &samples)?)
}

fn transforms() -> Vec<Transform> {
    #[allow(unused_mut)] // only mutated when the `mp3` feature is enabled
    let mut transforms = vec![
        Transform::Volume(0.5),
        Transform::Volume(2.0),
        Transform::AddNoise {
            amplitude: 1.0,
            seed: 1,
        },
        Transform::AddNoise {
            amplitude: 5.0,
            seed: 2,
        },
        Transform::QuantizeBits(12),
        Transform::QuantizeBits(8),
        Transform::Truncate(4096),
        Transform::Crop {
            start: 1024,
            end: 5120,
        },
        Transform::ResampleNearest(0.5),
        Transform::ResampleNearest(2.0),
        Transform::ToMono,
        Transform::ToStereo,
    ];
    #[cfg(feature = "mp3")]
    transforms.extend([
        Transform::Mp3 { bitrate_kbps: 128 },
        Transform::Mp3 { bitrate_kbps: 64 },
    ]);
    transforms
}

fn report(name: &str, audio: &PcmAudio) -> Result<(), Box<dyn std::error::Error>> {
    let results = measure_pipeline(audio, DATA, PASSWORD, &transforms())?;
    println!("## {name}");
    println!(
        "{:<38} {:>7} {:>7} {:>6} {:>6} {:>8} {:>9}",
        "transform", "out", "clipped", "delay", "bits", "BER", "recovered"
    );
    for result in results {
        let ber = result
            .ber
            .map_or_else(|| "n/a".to_string(), |ber| format!("{ber:.4}"));
        let delay = result
            .delay_frames
            .map_or_else(|| "-".to_string(), |delay| delay.to_string());
        println!(
            "{:<38} {:>7} {:>7} {:>6} {:>6} {:>8} {:>9}",
            result.transform,
            result.output_samples,
            result.clipped_samples,
            delay,
            result.compared_bits,
            ber,
            result.payload_recovered
        );
        if let Some(error) = result.error {
            println!("  measurement error: {error}");
        }
    }
    println!();
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    report("mono 16 bits, 8192 frames", &mono_signal()?)?;
    report("stereo 16 bits, 8192 frames (L != R)", &stereo_signal()?)?;
    Ok(())
}
