//! Times the format v2 pipeline on a synthetic in-memory signal.
//!
//! Reproduce with:
//!
//! ```sh
//! cargo run --release --example pipeline_bench
//! ```
//!
//! The signal is 5 minutes of 44.1 kHz 16-bit stereo (26.5 million samples),
//! the payload is 15 bytes. WAV reading and writing are not included; see
//! `docs/ALGORITHMS.md` for end-to-end CLI measurements.

use std::time::Instant;

use freqveil::audio::PcmAudio;
use freqveil::pipeline;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let frames = 44_100 * 300;
    let samples: Vec<i32> = (0..frames * 2)
        .map(|n| {
            let t = (n / 2) as f64;
            let value = 8000.0 * (t * 0.0627).sin() + 3000.0 * (t * 0.31).sin();
            if n % 2 == 0 {
                value as i32
            } else {
                -(value as i32) / 2
            }
        })
        .collect();
    let audio = PcmAudio::new(2, 44_100, 16, samples)?;
    let payload = b"hello long file";

    let start = Instant::now();
    let capacity = pipeline::capacity(&audio)?;
    let capacity_time = start.elapsed();

    let start = Instant::now();
    let encoded = pipeline::encode(&audio, payload, b"bench-password")?;
    let encode_time = start.elapsed();

    let start = Instant::now();
    let embedded = pipeline::extract_embedded(&encoded.audio)?;
    let extract_time = start.elapsed();

    let start = Instant::now();
    let data = embedded.decrypt(b"bench-password")?;
    let decrypt_time = start.elapsed();
    assert_eq!(data, payload);

    println!("samples: {}", audio.samples().len());
    println!("net capacity: {} bytes", capacity.max_user_bytes);
    println!("capacity:          {capacity_time:?}");
    println!("encode (incl. Argon2id and verification): {encode_time:?}");
    println!("extract (no password):                    {extract_time:?}");
    println!("decrypt (Argon2id + AES-GCM):             {decrypt_time:?}");
    Ok(())
}
