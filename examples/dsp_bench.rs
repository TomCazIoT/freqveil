use std::time::Instant;

use freqveil::dsp::{BlockDct, BlockDctConfig};

fn main() {
    let size = 1024usize;
    let iterations = 100usize;
    let samples: Vec<f64> = (0..size * 1000).map(|n| (n as f64 * 0.017).sin()).collect();

    let config = BlockDctConfig::rectangular(size).expect("valid config");
    let transform = BlockDct::new(config).expect("valid transform");

    let start = Instant::now();
    for _ in 0..iterations {
        let spectrum = transform
            .analyze(&samples)
            .expect("analysis should succeed");
        let _ = transform
            .synthesize(&spectrum)
            .expect("synthesis should succeed");
    }
    let elapsed = start.elapsed();
    println!(
        "DCT blocks: size={}, samples={}, iterations={}, elapsed={:.3}s, per_iteration={:.3}ms",
        size,
        samples.len(),
        iterations,
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1000.0 / iterations as f64
    );
}
