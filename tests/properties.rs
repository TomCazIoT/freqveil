//! Property-based tests for the parsers and the bit packing.
//!
//! Parsers read untrusted data (a stego file can be crafted), so they must
//! never panic, and the framing must reject any single-bit corruption.

use freqveil::crypto::{self, CryptoParams};
use freqveil::steganography::{
    bits_to_bytes, bytes_to_bits, CarrierTransform, ChannelLayout, EmbeddedFrame, FrameParams,
    PayloadAlgorithm, TestPayload,
};
use proptest::prelude::*;

fn frame_params() -> FrameParams {
    FrameParams::new(
        CarrierTransform::BlockDct,
        6,
        11,
        ChannelLayout::BlockInterleaved,
    )
    .expect("valid frame parameters")
}

fn flip_bit(bytes: &[u8], bit: usize) -> Vec<u8> {
    let mut flipped = bytes.to_vec();
    let index = bit % (flipped.len() * 8);
    flipped[index / 8] ^= 1 << (index % 8);
    flipped
}

proptest! {
    #[test]
    fn bits_round_trip(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let bits = bytes_to_bits(&bytes).expect("packing succeeds");
        prop_assert_eq!(bits.len(), bytes.len() * 8);
        prop_assert!(bits.iter().all(|bit| *bit <= 1));
        prop_assert_eq!(bits_to_bytes(&bits).expect("unpacking succeeds"), bytes);
    }

    #[test]
    fn bits_to_bytes_never_panics(bits in proptest::collection::vec(any::<u8>(), 0..256)) {
        let _ = bits_to_bytes(&bits);
    }

    #[test]
    fn test_payload_round_trips(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        let payload = TestPayload::new(PayloadAlgorithm::BlockDct, data).expect("valid payload");
        let encoded = payload.encode().expect("encoding succeeds");
        prop_assert_eq!(TestPayload::decode(&encoded).expect("decoding succeeds"), payload);
    }

    #[test]
    fn test_payload_decode_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let _ = TestPayload::decode(&bytes);
    }

    #[test]
    fn test_payload_rejects_any_single_bit_flip(
        data in proptest::collection::vec(any::<u8>(), 0..64),
        bit in any::<usize>(),
    ) {
        let payload = TestPayload::new(PayloadAlgorithm::BlockDct, data).expect("valid payload");
        let encoded = payload.encode().expect("encoding succeeds");
        prop_assert!(TestPayload::decode(&flip_bit(&encoded, bit)).is_err());
    }

    #[test]
    fn frame_round_trips(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        let frame = EmbeddedFrame::new(frame_params(), data).expect("valid frame");
        let encoded = frame.encode().expect("encoding succeeds");
        prop_assert_eq!(EmbeddedFrame::decode(&encoded).expect("decoding succeeds"), frame);
    }

    #[test]
    fn frame_decode_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
        let _ = EmbeddedFrame::decode(&bytes);
        let _ = EmbeddedFrame::validate_header(&bytes);
        let _ = EmbeddedFrame::peek_version(&bytes);
    }

    #[test]
    fn frame_rejects_any_single_bit_flip(
        data in proptest::collection::vec(any::<u8>(), 0..64),
        bit in any::<usize>(),
    ) {
        let frame = EmbeddedFrame::new(frame_params(), data).expect("valid frame");
        let encoded = frame.encode().expect("encoding succeeds");
        prop_assert!(EmbeddedFrame::decode(&flip_bit(&encoded, bit)).is_err());
    }

    /// Random bytes essentially never carry the `FVCR` magic, so this checks
    /// the header parser without running Argon2.
    #[test]
    fn decrypt_never_panics_on_random_bytes(
        bytes in proptest::collection::vec(any::<u8>(), 0..256),
    ) {
        let _ = crypto::decrypt(&bytes, b"password");
    }
}

/// Every strict prefix of a valid container is rejected. The declared length
/// no longer matches, so Argon2 is not run and the test stays fast.
#[test]
fn decrypt_rejects_every_truncation() {
    let params = CryptoParams::new(8, 1, 1).expect("minimal Argon2 parameters");
    let container =
        crypto::encrypt_with_params(b"truncate me", b"password", params).expect("encryption");
    for length in 0..container.len() {
        assert!(
            crypto::decrypt(&container[..length], b"password").is_err(),
            "prefix of {length} bytes was accepted"
        );
    }
}
