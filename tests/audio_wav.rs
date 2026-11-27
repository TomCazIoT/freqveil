use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use freqveil::audio::{AudioError, PcmAudio};

static NEXT_FILE_ID: AtomicU64 = AtomicU64::new(0);

struct TempWav(PathBuf);

impl TempWav {
    fn new() -> Self {
        let id = NEXT_FILE_ID.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("freqveil-{}-{id}.wav", std::process::id())))
    }
}

impl Drop for TempWav {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn integer_pcm_round_trips_for_supported_depths_and_channel_counts() {
    for bits_per_sample in [8, 16, 24, 32] {
        let minimum = (-(1_i64 << (bits_per_sample - 1))) as i32;
        let maximum = ((1_i64 << (bits_per_sample - 1)) - 1) as i32;

        for channels in [1, 2] {
            let audio = PcmAudio::new(
                channels,
                48_000,
                bits_per_sample,
                vec![minimum, -1, 0, maximum],
            )
            .expect("valid PCM samples should be accepted");
            let file = TempWav::new();

            audio.write_wav(&file.0).expect("PCM WAV should be written");
            let decoded = PcmAudio::read_wav(&file.0).expect("PCM WAV should be read");

            assert_eq!(decoded, audio);
            let frames = 4.0 / f64::from(channels);
            assert_eq!(decoded.duration_seconds(), frames / 48_000.0);
        }
    }
}

#[test]
fn rejects_float_wav() {
    let file = TempWav::new();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer =
        hound::WavWriter::create(&file.0, spec).expect("test float WAV should be created");
    writer
        .write_sample(0.25_f32)
        .expect("test float sample should be written");
    writer
        .finalize()
        .expect("test float WAV should be finalized");

    assert!(matches!(
        PcmAudio::read_wav(&file.0),
        Err(AudioError::UnsupportedSampleFormat)
    ));
}

#[test]
fn rejects_invalid_wav_and_invalid_pcm_metadata() {
    let file = TempWav::new();
    fs::write(&file.0, b"not a WAV file").expect("invalid test input should be written");

    assert!(matches!(
        PcmAudio::read_wav(&file.0),
        Err(AudioError::ReadWav { .. })
    ));
    assert!(matches!(
        PcmAudio::new(3, 48_000, 16, vec![0, 0, 0]),
        Err(AudioError::UnsupportedChannels(3))
    ));
    assert!(matches!(
        PcmAudio::new(1, 48_000, 16, vec![i32::from(i16::MAX) + 1]),
        Err(AudioError::SampleOutOfRange { .. })
    ));
    assert!(matches!(
        PcmAudio::new(1, 0, 16, vec![0]),
        Err(AudioError::InvalidSampleRate)
    ));
    assert!(matches!(
        PcmAudio::new(1, 48_000, 12, vec![0]),
        Err(AudioError::UnsupportedBitDepth(12))
    ));
    assert!(matches!(
        PcmAudio::new(2, 48_000, 16, vec![0, 0, 0]),
        Err(AudioError::InvalidSampleCount {
            samples: 3,
            channels: 2
        })
    ));
}

#[test]
fn reads_reference_wav_bytes() {
    let samples: [i16; 4] = [1, -1, i16::MAX, i16::MIN];
    let data_len = u32::try_from(samples.len() * 2).expect("test data length fits in u32");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&192_000_u32.to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }

    let file = TempWav::new();
    fs::write(&file.0, &bytes).expect("reference WAV should be written");
    let audio = PcmAudio::read_wav(&file.0).expect("reference WAV should be read");

    assert_eq!(audio.channels(), 2);
    assert_eq!(audio.sample_rate(), 48_000);
    assert_eq!(audio.bits_per_sample(), 16);
    assert_eq!(audio.samples(), &[1, -1, 32_767, -32_768]);
    assert_eq!(audio.duration_seconds(), 2.0 / 48_000.0);
}

#[test]
fn refuses_to_overwrite_existing_output() {
    let file = TempWav::new();
    let original = PcmAudio::new(1, 48_000, 16, vec![1, 2]).expect("valid PCM");
    let replacement = PcmAudio::new(1, 48_000, 16, vec![3, 4]).expect("valid PCM");
    original
        .write_wav(&file.0)
        .expect("first write should succeed");
    let original_bytes = fs::read(&file.0).expect("written WAV should be readable");

    assert!(matches!(
        replacement.write_wav(&file.0),
        Err(AudioError::OutputExists(_))
    ));
    assert_eq!(
        fs::read(&file.0).expect("original WAV should remain readable"),
        original_bytes
    );
}

#[test]
fn saturating_conversion_clips_and_counts() {
    let (audio, clipped) =
        PcmAudio::from_f64_samples_saturating(1, 48_000, 8, &[-200.0, -128.4, 0.6, 127.4, 300.0])
            .expect("conversion should succeed");
    assert_eq!(audio.samples(), &[-128, -128, 1, 127, 127]);
    assert_eq!(clipped, 2);
    assert!(PcmAudio::from_f64_samples_saturating(1, 48_000, 16, &[f64::NAN]).is_err());
    assert!(PcmAudio::from_f64_samples_saturating(1, 48_000, 0, &[0.0]).is_err());
}
