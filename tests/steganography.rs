use freqveil::steganography::{
    bits_to_bytes, bytes_to_bits, BitError, PayloadAlgorithm, PayloadCapacity, PayloadError,
    TestPayload, FORMAT_VERSION, HEADER_LEN, MAGIC, MAX_PAYLOAD_BYTES, OVERHEAD_BYTES,
};

fn encode(data: &[u8]) -> Vec<u8> {
    TestPayload::new(PayloadAlgorithm::BlockDct, data.to_vec())
        .expect("test payload should be valid")
        .encode()
        .expect("test payload should encode")
}

#[test]
fn payload_round_trips_and_reports_its_length() {
    for data in [
        Vec::new(),
        vec![0x00],
        b"Rendez-vous a 22h".to_vec(),
        (0..=255).collect(),
    ] {
        let payload = TestPayload::new(PayloadAlgorithm::BlockDct, data.clone())
            .expect("payload should be valid");
        let encoded = payload.encode().expect("encoding should succeed");

        assert_eq!(payload.data(), data.as_slice());
        assert_eq!(payload.encoded_len(), OVERHEAD_BYTES + data.len());
        assert_eq!(encoded.len(), payload.encoded_len());
        assert_eq!(&encoded[..4], &MAGIC);
        assert_eq!(encoded[4], FORMAT_VERSION);
        assert_eq!(encoded[5], PayloadAlgorithm::BlockDct.id());

        let decoded = TestPayload::decode(&encoded).expect("decoding should succeed");
        assert_eq!(decoded, payload);
    }
}

#[test]
fn payload_rejects_invalid_header_fields() {
    let original = encode(b"secret");
    assert!(matches!(
        TestPayload::decode(&[]),
        Err(PayloadError::TooShort { .. })
    ));

    let mut bad_magic = original.clone();
    bad_magic[0] ^= 0xff;
    assert!(matches!(
        TestPayload::decode(&bad_magic),
        Err(PayloadError::InvalidMagic)
    ));

    let mut bad_version = original.clone();
    bad_version[4] = 2;
    assert!(matches!(
        TestPayload::decode(&bad_version),
        Err(PayloadError::UnsupportedVersion(2))
    ));

    let mut bad_algorithm = original.clone();
    bad_algorithm[5] = 1;
    assert!(matches!(
        TestPayload::decode(&bad_algorithm),
        Err(PayloadError::UnsupportedAlgorithm(1))
    ));

    let mut bad_flags = original.clone();
    bad_flags[6] = 1;
    assert!(matches!(
        TestPayload::decode(&bad_flags),
        Err(PayloadError::ReservedFlags(1))
    ));
}

#[test]
fn payload_rejects_truncation_trailing_bytes_and_corruption() {
    let original = encode(b"secret");

    assert!(matches!(
        TestPayload::decode(&original[..HEADER_LEN - 1]),
        Err(PayloadError::TooShort { .. })
    ));

    let truncated = &original[..original.len() - 1];
    assert!(matches!(
        TestPayload::decode(truncated),
        Err(PayloadError::Truncated { .. })
    ));

    let mut trailing = original.clone();
    trailing.push(0);
    assert!(matches!(
        TestPayload::decode(&trailing),
        Err(PayloadError::TrailingBytes { .. })
    ));

    let mut corrupted = original.clone();
    let last = corrupted.len() - 1;
    corrupted[last] ^= 0x01;
    assert!(matches!(
        TestPayload::decode(&corrupted),
        Err(PayloadError::ChecksumMismatch { .. })
    ));
}

#[test]
fn bits_round_trip_in_most_significant_bit_first_order() {
    let bytes: Vec<u8> = (0..=u8::MAX).collect();
    let bits = bytes_to_bits(&bytes).expect("bytes should expand");
    assert_eq!(bits.len(), bytes.len() * 8);
    assert_eq!(&bits[..8], &[0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(&bits[8..16], &[0, 0, 0, 0, 0, 0, 0, 1]);

    let decoded = bits_to_bytes(&bits).expect("bits should pack");
    assert_eq!(decoded, bytes);
}

#[test]
fn bits_reject_invalid_values_and_partial_bytes() {
    assert!(matches!(
        bits_to_bytes(&[0, 1, 2, 0, 0, 0, 0, 0]),
        Err(BitError::InvalidBit { index: 2, value: 2 })
    ));
    assert!(matches!(
        bits_to_bytes(&[0; 7]),
        Err(BitError::IncompleteByte(7))
    ));
}

#[test]
fn capacity_accounts_for_the_format_overhead() {
    let empty = PayloadCapacity::from_coefficient_bits(0);
    assert_eq!(empty.payload_bytes(), 0);
    assert!(!empty.can_hold(0));

    let one_byte = PayloadCapacity::from_coefficient_bits(OVERHEAD_BYTES * 8 + 8);
    assert_eq!(one_byte.overhead_bits(), OVERHEAD_BYTES * 8);
    assert_eq!(one_byte.net_bits(), 8);
    assert_eq!(one_byte.payload_bytes(), 1);
    assert!(one_byte.can_hold(1));
    assert!(!one_byte.can_hold(2));

    let below = PayloadCapacity::from_coefficient_bits(OVERHEAD_BYTES * 8 + 7);
    assert_eq!(below.payload_bytes(), 0);
    assert!(!below.can_hold(1));

    assert_eq!(
        PayloadCapacity::required_bits(1),
        Some(OVERHEAD_BYTES * 8 + 8)
    );
}

#[test]
fn capacity_matches_encoded_payload_size() {
    let payload = TestPayload::new(PayloadAlgorithm::BlockDct, vec![0x5a; 10])
        .expect("payload should be valid");
    let required = payload.encoded_len() * 8;
    let capacity = PayloadCapacity::from_coefficient_bits(required);

    assert_eq!(capacity.payload_bytes(), 10);
    assert!(capacity.can_hold(10));
    assert!(!capacity.can_hold(11));
    if let Some(too_many) = MAX_PAYLOAD_BYTES.checked_add(1) {
        assert!(!capacity.can_hold(too_many));
    }
}
