use std::collections::TryReserveError;

use crc32fast::hash;
use thiserror::Error;

/// Magic bytes identifying the unencrypted test payload.
pub const MAGIC: [u8; 4] = *b"FVTP";
/// Current test payload format version.
pub const FORMAT_VERSION: u8 = 1;
/// Header length before the payload data.
pub const HEADER_LEN: usize = 12;
/// CRC-32 length after the payload data.
pub const CHECKSUM_LEN: usize = 4;
/// Fixed format overhead: header plus checksum.
pub const OVERHEAD_BYTES: usize = HEADER_LEN + CHECKSUM_LEN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PayloadAlgorithm {
    BlockDct = 0,
    BlockFft = 1,
}

impl PayloadAlgorithm {
    pub const fn id(self) -> u8 {
        self as u8
    }

    pub fn from_id(id: u8) -> Result<Self, PayloadError> {
        match id {
            0 => Ok(Self::BlockDct),
            1 => Ok(Self::BlockFft),
            other => Err(PayloadError::UnsupportedAlgorithm(other)),
        }
    }
}

#[derive(Debug, Error)]
pub enum PayloadError {
    #[error("payload is too short: expected at least {minimum} bytes, got {actual}")]
    TooShort { actual: usize, minimum: usize },
    #[error("invalid payload magic")]
    InvalidMagic,
    #[error("unsupported payload format version {0}")]
    UnsupportedVersion(u8),
    #[error("unsupported payload algorithm id {0}")]
    UnsupportedAlgorithm(u8),
    #[error("reserved payload flags must be zero, got 0x{0:04x}")]
    ReservedFlags(u16),
    #[error("payload is truncated: expected {expected} bytes, got {actual}")]
    Truncated { expected: usize, actual: usize },
    #[error("payload has trailing bytes: expected {expected} bytes, got {actual}")]
    TrailingBytes { expected: usize, actual: usize },
    #[error("payload length {0} does not fit in the format's 32-bit length field")]
    PayloadTooLarge(usize),
    #[error("payload checksum mismatch: expected 0x{expected:08x}, got 0x{actual:08x}")]
    ChecksumMismatch { expected: u32, actual: u32 },
    #[error("could not reserve memory for {count} payload bytes: {source}")]
    Allocation {
        count: usize,
        #[source]
        source: TryReserveError,
    },
}

/// Unencrypted payload used by the first embedding experiments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestPayload {
    algorithm: PayloadAlgorithm,
    data: Vec<u8>,
}

impl TestPayload {
    pub fn new(algorithm: PayloadAlgorithm, data: Vec<u8>) -> Result<Self, PayloadError> {
        if data.len() > u32::MAX as usize {
            return Err(PayloadError::PayloadTooLarge(data.len()));
        }
        if data.len().checked_add(OVERHEAD_BYTES).is_none() {
            return Err(PayloadError::PayloadTooLarge(data.len()));
        }
        Ok(Self { algorithm, data })
    }

    pub fn algorithm(&self) -> PayloadAlgorithm {
        self.algorithm
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn encoded_len(&self) -> usize {
        OVERHEAD_BYTES + self.data.len()
    }

    /// Encodes the payload with its header and CRC-32.
    pub fn encode(&self) -> Result<Vec<u8>, PayloadError> {
        let total = self.encoded_len();
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(total)
            .map_err(|source| PayloadError::Allocation {
                count: total,
                source,
            })?;

        bytes.extend_from_slice(&MAGIC);
        bytes.push(FORMAT_VERSION);
        bytes.push(self.algorithm.id());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        let length = u32::try_from(self.data.len())
            .map_err(|_| PayloadError::PayloadTooLarge(self.data.len()))?;
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(&self.data);
        let checksum = hash(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());

        Ok(bytes)
    }

    /// Validates the fixed header and returns the declared data length.
    ///
    /// Only the first [`HEADER_LEN`] bytes are inspected. Signature, version,
    /// algorithm and reserved flags are checked before the length is trusted,
    /// so random data is reported as [`PayloadError::InvalidMagic`] rather
    /// than as an implausible length.
    pub fn validate_header(bytes: &[u8]) -> Result<(PayloadAlgorithm, usize), PayloadError> {
        if bytes.len() < HEADER_LEN {
            return Err(PayloadError::TooShort {
                actual: bytes.len(),
                minimum: HEADER_LEN,
            });
        }
        if bytes[..4] != MAGIC {
            return Err(PayloadError::InvalidMagic);
        }

        let version = bytes[4];
        if version != FORMAT_VERSION {
            return Err(PayloadError::UnsupportedVersion(version));
        }
        let algorithm = PayloadAlgorithm::from_id(bytes[5])?;
        let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
        if flags != 0 {
            return Err(PayloadError::ReservedFlags(flags));
        }

        let length = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let length =
            usize::try_from(length).map_err(|_| PayloadError::PayloadTooLarge(length as usize))?;
        Ok((algorithm, length))
    }

    /// Decodes a complete payload, including header, data and checksum.
    pub fn decode(bytes: &[u8]) -> Result<Self, PayloadError> {
        if bytes.len() < OVERHEAD_BYTES {
            return Err(PayloadError::TooShort {
                actual: bytes.len(),
                minimum: OVERHEAD_BYTES,
            });
        }
        let (algorithm, length) = Self::validate_header(bytes)?;
        let expected = HEADER_LEN
            .checked_add(length)
            .and_then(|total| total.checked_add(CHECKSUM_LEN))
            .ok_or(PayloadError::PayloadTooLarge(length))?;
        if bytes.len() < expected {
            return Err(PayloadError::Truncated {
                expected,
                actual: bytes.len(),
            });
        }
        if bytes.len() > expected {
            return Err(PayloadError::TrailingBytes {
                expected,
                actual: bytes.len(),
            });
        }

        let checksum_offset = HEADER_LEN + length;
        let stored_checksum = u32::from_le_bytes([
            bytes[checksum_offset],
            bytes[checksum_offset + 1],
            bytes[checksum_offset + 2],
            bytes[checksum_offset + 3],
        ]);
        let actual_checksum = hash(&bytes[..checksum_offset]);
        if stored_checksum != actual_checksum {
            return Err(PayloadError::ChecksumMismatch {
                expected: stored_checksum,
                actual: actual_checksum,
            });
        }

        let mut data = Vec::new();
        data.try_reserve_exact(length)
            .map_err(|source| PayloadError::Allocation {
                count: length,
                source,
            })?;
        data.extend_from_slice(&bytes[HEADER_LEN..checksum_offset]);

        Ok(Self { algorithm, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_header_is_stable() {
        let payload =
            TestPayload::new(PayloadAlgorithm::BlockDct, b"abc".to_vec()).expect("valid payload");
        let encoded = payload.encode().expect("encoding should succeed");

        assert_eq!(&encoded[..4], b"FVTP");
        assert_eq!(encoded[4], FORMAT_VERSION);
        assert_eq!(encoded[5], PayloadAlgorithm::BlockDct.id());
        assert_eq!(u16::from_le_bytes([encoded[6], encoded[7]]), 0);
        assert_eq!(
            u32::from_le_bytes([encoded[8], encoded[9], encoded[10], encoded[11]]),
            3
        );
        assert_eq!(&encoded[HEADER_LEN..HEADER_LEN + 3], b"abc");
        assert_eq!(encoded.len(), OVERHEAD_BYTES + 3);
        let checksum = u32::from_le_bytes([
            encoded[HEADER_LEN + 3],
            encoded[HEADER_LEN + 4],
            encoded[HEADER_LEN + 5],
            encoded[HEADER_LEN + 6],
        ]);
        assert_eq!(checksum, hash(&encoded[..HEADER_LEN + 3]));
    }

    #[test]
    fn empty_and_binary_payloads_round_trip() {
        for data in [Vec::new(), vec![0], vec![0xff; 17], (0..=255).collect()] {
            let payload = TestPayload::new(PayloadAlgorithm::BlockDct, data)
                .expect("payload should be valid");
            let encoded = payload.encode().expect("encoding should succeed");
            let decoded = TestPayload::decode(&encoded).expect("decoding should succeed");
            assert_eq!(decoded, payload);
        }
    }
}
