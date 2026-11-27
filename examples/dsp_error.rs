use freqveil::dsp::{BlockDct, BlockDctConfig, Dct};

fn signal(length: usize) -> Vec<f64> {
    (0..length)
        .map(|n| {
            let n = n as f64;
            0.7 * (0.071 * n).sin() + 0.2 * (0.193 * n).cos() + 0.05 * (0.017 * n).sin()
        })
        .collect()
}

fn max_error(left: &[f64], right: &[f64]) -> f64 {
    left.iter()
        .zip(right.iter())
        .map(|(left, right)| (left - right).abs())
        .fold(0.0, f64::max)
}

fn main() {
    for size in [2, 3, 4, 5, 8, 16, 32, 64, 128, 256, 1024] {
        let dct = Dct::new(size).expect("dct");
        let input = signal(size);
        let output = dct
            .inverse(&dct.forward(&input).expect("forward"))
            .expect("inverse");
        println!(
            "dct size {size:4}: max error {:.3e}",
            max_error(&input, &output)
        );
    }

    for size in [16, 64, 256, 1024] {
        let config = BlockDctConfig::rectangular(size).expect("config");
        let transform = BlockDct::new(config).expect("transform");
        let input = signal(10_000);
        let output = transform
            .synthesize(&transform.analyze(&input).expect("analyze"))
            .expect("synthesize");
        println!(
            "rect size {size:4}: max error {:.3e}",
            max_error(&input, &output)
        );
    }

    for size in [16, 64, 256, 1024] {
        let config = BlockDctConfig::sine_overlap(size).expect("config");
        let transform = BlockDct::new(config).expect("transform");
        let input = signal(10_000);
        let output = transform
            .synthesize(&transform.analyze(&input).expect("analyze"))
            .expect("synthesize");
        println!(
            "sine size {size:4}: max error {:.3e}",
            max_error(&input, &output)
        );
    }
}
