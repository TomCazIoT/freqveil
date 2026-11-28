//! Embedded frame, format version 2.
//!
//! The frame is the byte sequence written into the coefficients by
//! `freqveil encode`. Unlike the version 1 test payload, its header describes
//! the carrier parameters (transform, block size, relative quantisation step
//! and channel layout), so a decoder can check that it reads the signal the
//! way it was written. The layout is documented in `docs/FORMAT.md`.

use std::collections::TryReserveError;

use crc32fast::hash;
use thiserror::Error;

use super::payload::MAGIC;

/// Format version written in byte 4.
pub const FRAME_VERSION: u8 = 2;
/// Header length before the data.
pub const FRAME_HEADER_LEN: usize = 16;
/// CRC-32 length after the data.
pub const FRAME_CHECKSUM_LEN: usize = 4;
/// Fixed frame overhead: header plus checksum.
pub const FRAME_OVERHEAD_BYTES: usize = FRAME_HEADER_LEN + FRAME_CHECKSUM_LEN;

/// Largest accepted `log2(block size)`.
const MAX_BLOCK_SIZE_LOG2: u8 = 16;
/// Largest accepted relative step exponent.
const MAX_RELATIVE_STEP_LOG2: u8 = 31;

/// Transform whose coefficients carry the bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CarrierTransform {
    /// Orthonormal DCT on rectangular, non-overlapping blocks.
    BlockDct = 0,
    /// Complex FFT on rectangular, non-overlapping blocks.
    BlockFft = 1,
}

impl CarrierTransform {
    fn from_id(id: u8) -> Result<Self, FrameError> {
        match id {
            0 => Ok(Self::BlockDct),
            1 => Ok(Self::BlockFft),
            other => Err(FrameError::UnsupportedTransform(other)),
        }
    }
}

/// Order in which blocks of several channels receive bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ChannelLayout {
    /// Channels are processed separately; bits fill block 0 of every channel
    /// in channel order, then block 1 of every channel, and so on.
    BlockInterleaved = 0,
}

impl ChannelLayout {
    fn from_id(id: u8) -> Result<Self, FrameError> {
        match id {
            0 => Ok(Self::BlockInterleaved),
            other => Err(FrameError::UnsupportedLayout(other)),
        }
    }
}

/// Carrier parameters stored in the frame header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameParams {
    transform: CarrierTransform,
    block_size_log2: u8,
    relative_step_log2: u8,
    layout: ChannelLayout,
}

impl FrameParams {
    /// Builds and validates frame parameters.
    ///
    /// `relative_step_log2` is `r` in `Q = full_scale * 2^-r`, where
    /// `full_scale = 2^(bits_per_sample - 1)`.
    pub fn new(
        transform: CarrierTransform,
        block_size_log2: u8,
        relative_step_log2: u8,
        layout: ChannelLayout,
    ) -> Result<Self, FrameError> {
        if block_size_log2 == 0 || block_size_log2 > MAX_BLOCK_SIZE_LOG2 {
            return Err(FrameError::InvalidBlockSize(block_size_log2));
        }
        if relative_step_log2 > MAX_RELATIVE_STEP_LOG2 {
            return Err(FrameError::InvalidStep(relative_step_log2));
        }
        Ok(Self {
            transform,
            block_size_log2,
            relative_step_log2,
            layout,
        })
    }

    pub fn transform(&self) -> CarrierTransform {
        self.transform
    }

    pub fn block_size_log2(&self) -> u8 {
        self.block_size_log2
    }

    pub fn block_size(&self) -> usize {
        1usize << self.block_size_log2
    }

    pub fn relative_step_log2(&self) -> u8 {
        self.relative_step_log2
    }

    pub fn layout(&self) -> ChannelLayout {
        self.layout
    }
}

#[derive(Debug, Error)]
pub enum FrameError {
    #[error("frame is too short: expected at least {minimum} bytes, got {actual}")]
    TooShort { actual: usize, minimum: usize },
    #[error("invalid frame magic")]
    InvalidMagic,
    #[error("unsupported frame format version {0}")]
    UnsupportedVersion(u8),
    #[error("unsupported carrier transform id {0}")]
    UnsupportedTransform(u8),
    #[error("unsupported channel layout id {0}")]
    UnsupportedLayout(u8),
    #[error("invalid block size exponent {0}")]
    InvalidBlockSize(u8),
    #[error("invalid relative quantisation step exponent {0}")]
    InvalidStep(u8),
    #[error("reserved frame fields must be zero")]
    ReservedField,
    #[error("frame data length {0} does not fit in the 32-bit length field")]
    DataTooLarge(usize),
    #[error("frame is truncated: expected {expected} bytes, got {actual}")]
    Truncated { expected: usize, actual: usize },
    #[error("frame has trailing bytes: expected {expected} bytes, got {actual}")]
    TrailingBytes { expected: usize, actual: usize },
    #[error("frame checksum mismatch: expected 0x{expected:08x}, got 0x{actual:08x}")]
    ChecksumMismatch { expected: u32, actual: u32 },
    #[error("could not reserve memory for {count} frame bytes: {source}")]
    Allocation {
        count: usize,
        #[source]
        source: TryReserveError,
    },
}

/// Version 2 frame: carrier parameters plus opaque data (the crypto container).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedFrame {
    params: FrameParams,
    data: Vec<u8>,
}

impl EmbeddedFrame {
    pub fn new(params: FrameParams, data: Vec<u8>) -> Result<Self, FrameError> {
        if u32::try_from(data.len()).is_err() || data.len() > usize::MAX - FRAME_OVERHEAD_BYTES {
            return Err(FrameError::DataTooLarge(data.len()));
        }
        Ok(Self { params, data })
    }

    pub fn params(&self) -> FrameParams {
        self.params
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn into_data(self) -> Vec<u8> {
        self.data
    }

    pub fn encoded_len(&self) -> usize {
        FRAME_OVERHEAD_BYTES + self.data.len()
    }

    /// Serialises the header, data and CRC-32.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let total = self.encoded_len();
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(total)
            .map_err(|source| FrameError::Allocation {
                count: total,
                source,
            })?;
        let length = u32::try_from(self.data.len())
            .map_err(|_| FrameError::DataTooLarge(self.data.len()))?;

        bytes.extend_from_slice(&MAGIC);
        bytes.push(FRAME_VERSION);
        bytes.push(self.params.transform as u8);
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.push(self.params.block_size_log2);
        bytes.push(self.params.relative_step_log2);
        bytes.push(self.params.layout as u8);
        bytes.push(0);
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(&self.data);
        let checksum = hash(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        Ok(bytes)
    }

    /// Returns the format version if `bytes` starts with the freqveil magic.
    ///
    /// Used to choose between the version 1 and version 2 decoders.
    pub fn peek_version(bytes: &[u8]) -> Option<u8> {
        if bytes.len() > 4 && bytes[..4] == MAGIC {
            Some(bytes[4])
        } else {
            None
        }
    }

    /// Validates the fixed header and returns the parameters and data length.
    pub fn validate_header(bytes: &[u8]) -> Result<(FrameParams, usize), FrameError> {
        if bytes.len() < FRAME_HEADER_LEN {
            return Err(FrameError::TooShort {
                actual: bytes.len(),
                minimum: FRAME_HEADER_LEN,
            });
        }
        if bytes[..4] != MAGIC {
            return Err(FrameError::InvalidMagic);
        }
        if bytes[4] != FRAME_VERSION {
            return Err(FrameError::UnsupportedVersion(bytes[4]));
        }
        let transform = CarrierTransform::from_id(bytes[5])?;
        if bytes[6] != 0 || bytes[7] != 0 || bytes[11] != 0 {
            return Err(FrameError::ReservedField);
        }
        let layout = ChannelLayout::from_id(bytes[10])?;
        let params = FrameParams::new(transform, bytes[8], bytes[9], layout)?;
        let length = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let length = usize::try_from(length).map_err(|_| FrameError::DataTooLarge(usize::MAX))?;
        Ok((params, length))
    }

    /// Total encoded length announced by a valid header.
    pub fn encoded_len_for(data_len: usize) -> Option<usize> {
        data_len.checked_add(FRAME_OVERHEAD_BYTES)
    }

    /// Decodes a complete frame, verifying the header, length and CRC-32.
    pub fn decode(bytes: &[u8]) -> Result<Self, FrameError> {
        let (params, length) = Self::validate_header(bytes)?;
        let expected = Self::encoded_len_for(length).ok_or(FrameError::DataTooLarge(length))?;
        if bytes.len() < expected {
            return Err(FrameError::Truncated {
                expected,
                actual: bytes.len(),
            });
        }
        if bytes.len() > expected {
            return Err(FrameError::TrailingBytes {
                expected,
                actual: bytes.len(),
            });
        }

        let checksum_offset = FRAME_HEADER_LEN + length;
        let stored = u32::from_le_bytes([
            bytes[checksum_offset],
            bytes[checksum_offset + 1],
            bytes[checksum_offset + 2],
            bytes[checksum_offset + 3],
        ]);
        let actual = hash(&bytes[..checksum_offset]);
        if stored != actual {
            return Err(FrameError::ChecksumMismatch {
                expected: stored,
                actual,
            });
        }

        let mut data = Vec::new();
        data.try_reserve_exact(length)
            .map_err(|source| FrameError::Allocation {
                count: length,
                source,
            })?;
        data.extend_from_slice(&bytes[FRAME_HEADER_LEN..checksum_offset]);
        Ok(Self { params, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> FrameParams {
        FrameParams::new(
            CarrierTransform::BlockDct,
            6,
            11,
            ChannelLayout::BlockInterleaved,
        )
        .expect("valid params")
    }

    fn sample_frame() -> Vec<u8> {
        EmbeddedFrame::new(params(), b"abc".to_vec())
            .expect("valid frame")
            .encode()
            .expect("encoding should succeed")
    }

    #[test]
    fn header_layout_is_stable() {
        let bytes = sample_frame();
        assert_eq!(&bytes[..4], b"FVTP");
        assert_eq!(bytes[4], 2);
        assert_eq!(bytes[5], 0);
        assert_eq!(&bytes[6..8], &[0, 0]);
        assert_eq!(bytes[8], 6);
        assert_eq!(bytes[9], 11);
        assert_eq!(bytes[10], 0);
        assert_eq!(bytes[11], 0);
        assert_eq!(&bytes[12..16], &3u32.to_le_bytes());
        assert_eq!(&bytes[16..19], b"abc");
        assert_eq!(bytes.len(), FRAME_OVERHEAD_BYTES + 3);
        let checksum = u32::from_le_bytes([bytes[19], bytes[20], bytes[21], bytes[22]]);
        assert_eq!(checksum, hash(&bytes[..19]));
    }

    #[test]
    fn frames_round_trip() {
        for data in [Vec::new(), vec![0], (0..=255).collect()] {
            let frame = EmbeddedFrame::new(params(), data).expect("valid frame");
            let decoded = EmbeddedFrame::decode(&frame.encode().expect("encode")).expect("decode");
            assert_eq!(decoded, frame);
            assert_eq!(decoded.params().block_size(), 64);
        }
    }

    #[test]
    fn rejects_invalid_headers_and_corruption() {
        let good = sample_frame();
        let cases: [(usize, u8); 7] = [(0, b'X'), (4, 1), (5, 9), (6, 1), (8, 0), (10, 4), (11, 1)];
        for (offset, value) in cases {
            let mut bad = good.clone();
            bad[offset] = value;
            assert!(EmbeddedFrame::decode(&bad).is_err(), "offset {offset}");
        }
        assert!(matches!(
            EmbeddedFrame::decode(&good[..good.len() - 1]),
            Err(FrameError::Truncated { .. })
        ));
        let mut trailing = good.clone();
        trailing.push(0);
        assert!(matches!(
            EmbeddedFrame::decode(&trailing),
            Err(FrameError::TrailingBytes { .. })
        ));
        let mut corrupted = good.clone();
        corrupted[16] ^= 1;
        assert!(matches!(
            EmbeddedFrame::decode(&corrupted),
            Err(FrameError::ChecksumMismatch { .. })
        ));
        assert!(matches!(
            EmbeddedFrame::decode(&good[..10]),
            Err(FrameError::TooShort { .. })
        ));
    }

    #[test]
    fn peek_version_distinguishes_versions() {
        assert_eq!(EmbeddedFrame::peek_version(&sample_frame()), Some(2));
        assert_eq!(EmbeddedFrame::peek_version(b"FVTP\x01rest"), Some(1));
        assert_eq!(EmbeddedFrame::peek_version(b"nope\x02"), None);
    }
}
