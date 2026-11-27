use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use freqveil::audio::PcmAudio;
use freqveil::dsp::BlockDctConfig;
use freqveil::steganography::{embed, extract, PayloadAlgorithm, TestPayload};

static NEXT_FILE_ID: AtomicU64 = AtomicU64::new(0);

struct TempWav(PathBuf);

impl TempWav {
    fn new() -> Self {
        let id = NEXT_FILE_ID.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("freqveil-stego-{}-{id}.wav", std::process::id())))
    }
}

impl Drop for TempWav {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn test_signal(length: usize, amplitude: f64) -> Vec<f64> {
    (0..length)
        .map(|n| {
            let n = n as f64;
            amplitude * (0.071 * n).sin() + (amplitude * 0.25) * (0.193 * n).cos()
        })
        .collect()
}

#[test]
fn embeds_and_extracts_payload_through_a_16_bit_wav() {
    let samples = test_signal(4096, 1000.0);
    let audio = PcmAudio::from_f64_samples(1, 48_000, 16, &samples).expect("valid source audio");
    let payload = TestPayload::new(PayloadAlgorithm::BlockDct, b"wav payload".to_vec())
        .expect("valid payload");
    let config = BlockDctConfig::rectangular(64).expect("valid config");

    let stego_samples =
        embed(&audio.to_f64_samples(), &payload, config, 16.0).expect("embedding should succeed");
    let stego_audio =
        PcmAudio::from_f64_samples(1, 48_000, 16, &stego_samples).expect("valid stego audio");
    let file = TempWav::new();
    stego_audio
        .write_wav(&file.0)
        .expect("WAV should be written");

    let read = PcmAudio::read_wav(&file.0).expect("WAV should be read");
    let extracted =
        extract(&read.to_f64_samples(), config, 16.0).expect("extraction should succeed");
    assert_eq!(extracted, payload);
}

#[test]
fn embeds_and_extracts_payload_through_a_stereo_8_bit_wav() {
    let samples = test_signal(8192, 50.0);
    let interleaved: Vec<f64> = samples
        .iter()
        .flat_map(|sample| [*sample, -*sample])
        .collect();
    let audio = PcmAudio::from_f64_samples(2, 44_100, 8, &interleaved).expect("valid source audio");
    let payload =
        TestPayload::new(PayloadAlgorithm::BlockDct, b"stereo".to_vec()).expect("valid payload");
    let config = BlockDctConfig::rectangular(64).expect("valid config");

    let stego_samples =
        embed(&audio.to_f64_samples(), &payload, config, 16.0).expect("embedding should succeed");
    let stego_audio =
        PcmAudio::from_f64_samples(2, 44_100, 8, &stego_samples).expect("valid stego audio");
    let file = TempWav::new();
    stego_audio
        .write_wav(&file.0)
        .expect("WAV should be written");

    let read = PcmAudio::read_wav(&file.0).expect("WAV should be read");
    let extracted =
        extract(&read.to_f64_samples(), config, 16.0).expect("extraction should succeed");
    assert_eq!(extracted, payload);
}

#[test]
fn unmodified_wav_does_not_decode_as_a_payload() {
    let samples = test_signal(4096, 1000.0);
    let audio = PcmAudio::from_f64_samples(1, 48_000, 16, &samples).expect("valid source audio");
    let file = TempWav::new();
    audio.write_wav(&file.0).expect("WAV should be written");
    let read = PcmAudio::read_wav(&file.0).expect("WAV should be read");
    let config = BlockDctConfig::rectangular(64).expect("valid config");
    assert!(extract(&read.to_f64_samples(), config, 16.0).is_err());
}
