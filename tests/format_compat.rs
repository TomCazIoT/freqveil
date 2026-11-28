//! Frozen reference files: every supported format version must keep decoding.
//! See `tests/fixtures/README.md`.

use std::path::PathBuf;

use freqveil::audio::PcmAudio;
use freqveil::pipeline::{decode, extract_embedded};

const PASSWORD: &[u8] = b"fixture-password";

fn fixture(name: &str) -> PcmAudio {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    PcmAudio::read_wav(&path).expect("fixture should be readable")
}

#[test]
fn reference_files_decode_with_their_format_version() {
    for (name, version, message) in [
        ("v1_mono16.wav", 1, "freqveil v1 fixture mono16"),
        ("v1_stereo24.wav", 1, "freqveil v1 fixture stereo24"),
        ("v2_mono16.wav", 2, "freqveil v2 fixture mono16"),
        ("v2_stereo24.wav", 2, "freqveil v2 fixture stereo24"),
    ] {
        let audio = fixture(name);
        let embedded = extract_embedded(&audio).expect(name);
        assert_eq!(embedded.format_version(), version, "{name}");
        let data = embedded.decrypt(PASSWORD).expect(name);
        assert_eq!(data, message.as_bytes(), "{name}");
    }
}

#[test]
fn reference_files_reject_a_wrong_password() {
    for name in ["v1_mono16.wav", "v2_stereo24.wav"] {
        assert!(
            decode(&fixture(name), b"not the password").is_err(),
            "{name}"
        );
    }
}
