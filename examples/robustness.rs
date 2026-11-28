use freqveil::audio::PcmAudio;
use freqveil::dsp::BlockDctConfig;
use freqveil::robustness::{measure_dct, Transform};
use freqveil::steganography::{PayloadAlgorithm, TestPayload, QUANTIZATION_STEP};

fn main() {
    let samples: Vec<f64> = (0..8192)
        .map(|n| {
            let n = n as f64;
            1000.0 * (0.071 * n).sin() + 250.0 * (0.193 * n).cos()
        })
        .collect();
    let audio = PcmAudio::from_f64_samples(1, 48_000, 16, &samples).expect("valid audio");
    let payload = TestPayload::new(PayloadAlgorithm::BlockDct, b"robustness test".to_vec())
        .expect("valid payload");
    let config = BlockDctConfig::rectangular(64).expect("valid config");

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
    ];
    // MP3 transforms need `cargo run --example robustness --features mp3`.
    #[cfg(feature = "mp3")]
    transforms.extend([
        Transform::Mp3 { bitrate_kbps: 128 },
        Transform::Mp3 { bitrate_kbps: 64 },
    ]);

    let results = measure_dct(&audio, &payload, config, QUANTIZATION_STEP, &transforms);
    println!(
        "{:<28} {:>8} {:>8} {:>8} {:>10} {:>10}",
        "transform", "in", "out", "bits", "BER", "recovered"
    );
    for result in results {
        println!(
            "{:<28} {:>8} {:>8} {:>8} {:>10.4} {:>10}",
            result.transform,
            result.input_samples,
            result.output_samples,
            result.compared_bits,
            result.ber,
            result.payload_recovered
        );
        if let Some(error) = result.error {
            println!("  error: {error}");
        }
    }
}
