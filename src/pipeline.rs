//! End-to-end embedding pipeline shared by `encode`, `decode` and `analyze`.
//!
//! Format version 2 (written by [`encode`]):
//!
//! 1. the user data is encrypted into a [`crypto`] container (`FVCR`);
//! 2. the container is wrapped in a version 2 [`EmbeddedFrame`], whose header
//!    records the carrier parameters;
//! 3. the frame bits are distributed over the channels, block by block, and
//!    embedded by QIM in the AC coefficients of each channel's block DCT.
//!
//! The quantisation step is relative to full scale: `Q = 2^(bits - 1 - r)`
//! with `r = 11`, i.e. `Q = 16` for 16-bit PCM, `Q = 4096` for 24-bit PCM.
//! It never goes below 16, the smallest step that survives integer rounding
//! with 64-sample blocks. Version 1 files (interleaved samples, `Q = 16`,
//! nested `FVTP` framing) are still decoded by [`extract_embedded`].
//!
//! The data layout is documented in `docs/FORMAT.md` and the signal
//! processing in `docs/ALGORITHMS.md`.

use thiserror::Error;

use crate::audio::{AudioError, PcmAudio};
use crate::crypto::{self, CryptoError};
use crate::dsp::{BlockDctConfig, DspError};
use crate::steganography::{
    bits_to_bytes, bytes_to_bits, embed_bits, extract_bits, BitError, CarrierTransform,
    ChannelLayout, EmbeddedFrame, FrameError, FrameParams, PayloadError, StegoError, TestPayload,
    FRAME_HEADER_LEN, FRAME_OVERHEAD_BYTES, FRAME_VERSION, HEADER_LEN as V1_HEADER_LEN,
    OVERHEAD_BYTES as V1_OVERHEAD_BYTES, QUANTIZATION_STEP,
};

/// `log2` of the block size used by format version 2.
pub const BLOCK_SIZE_LOG2: u8 = 6;
/// Block size used by format versions 1 and 2.
pub const BLOCK_SIZE: usize = 1 << BLOCK_SIZE_LOG2;
/// Coefficient bits carried by one complete block (all AC coefficients).
pub const BITS_PER_BLOCK: usize = BLOCK_SIZE - 1;
/// Relative step exponent `r` in `Q = full_scale * 2^-r` (format version 2).
pub const RELATIVE_STEP_LOG2: u8 = 11;
/// Smallest step exponent: `Q = 2^4 = 16` survives integer PCM rounding.
const MIN_STEP_LOG2: u8 = 4;
/// Bytes added around the user data by format version 2.
pub const TOTAL_OVERHEAD_BYTES: usize = FRAME_OVERHEAD_BYTES + crypto::MIN_CONTAINER_LEN;

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error(transparent)]
    Audio(#[from] AudioError),
    #[error(transparent)]
    Dsp(#[from] DspError),
    #[error(transparent)]
    Stego(#[from] StegoError),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("embedded frame is invalid: {0}")]
    Frame(#[from] FrameError),
    #[error("embedded payload is invalid: {0}")]
    Payload(#[from] PayloadError),
    #[error(transparent)]
    Bit(#[from] BitError),
    #[error(
        "payload is {requested} bytes but this audio file can hold at most {available} bytes \
         of user data"
    )]
    CapacityExceeded { requested: usize, available: usize },
    #[error("password must not be empty")]
    EmptyPassword,
    #[error("no freqveil payload found")]
    NoPayload,
    #[error("embedded parameters do not match this file: {0}")]
    ParameterMismatch(String),
    #[error(
        "the signal is too close to full scale: {clipped} sample(s) would be clipped and the \
         payload would not survive; reduce the input level by at least {reduction_db:.1} dB"
    )]
    Clipping { clipped: usize, reduction_db: f64 },
    #[error("embedded payload could not be verified after PCM quantisation")]
    VerificationFailed,
    #[error("buffer size overflows the address space")]
    SizeOverflow,
}

/// Capacity of an audio file for format version 2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capacity {
    /// Number of channels carrying bits.
    pub channels: usize,
    /// Complete blocks per channel (a final partial block is never used).
    pub blocks_per_channel: usize,
    /// Total coefficient bits available.
    pub coefficient_bits: usize,
    /// Quantisation step in PCM sample units.
    pub step: f64,
    /// Frame overhead in bytes.
    pub frame_overhead_bytes: usize,
    /// Crypto container overhead in bytes.
    pub crypto_overhead_bytes: usize,
    /// Largest user payload in bytes.
    pub max_user_bytes: usize,
}

/// Result of a successful [`encode`].
#[derive(Clone, Debug)]
pub struct Encoded {
    /// Stego audio, same format as the input.
    pub audio: PcmAudio,
    /// Samples saturated to the PCM range (the payload was still verified).
    pub clipped: usize,
    /// Number of embedded bits.
    pub embedded_bits: usize,
    /// Capacity of the input.
    pub capacity: Capacity,
}

/// Encrypted container found in an audio file, before decryption.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Embedded {
    format_version: u8,
    container: Vec<u8>,
}

impl Embedded {
    /// Embedded format version (1 or 2).
    pub fn format_version(&self) -> u8 {
        self.format_version
    }

    /// Decrypts the container and returns the user data.
    pub fn decrypt(&self, password: &[u8]) -> Result<Vec<u8>, PipelineError> {
        if password.is_empty() {
            return Err(PipelineError::EmptyPassword);
        }
        let plaintext = crypto::decrypt(&self.container, password)?;
        match self.format_version {
            // Version 1 nests a second test payload inside the container.
            1 => Ok(TestPayload::decode(&plaintext)?.data().to_vec()),
            _ => Ok(plaintext),
        }
    }
}

/// Step exponent `log2(Q)` for a bit depth.
pub fn step_log2_for(bits_per_sample: u16) -> u8 {
    let full_scale_log2 = bits_per_sample.saturating_sub(1);
    let step = full_scale_log2.saturating_sub(u16::from(RELATIVE_STEP_LOG2));
    u8::try_from(step).unwrap_or(u8::MAX).max(MIN_STEP_LOG2)
}

/// Quantisation step for a bit depth, in PCM sample units.
pub fn step_for(bits_per_sample: u16) -> f64 {
    f64::from(1u32 << step_log2_for(bits_per_sample))
}

/// Relative step exponent recorded in the frame for a bit depth.
fn relative_step_log2_for(bits_per_sample: u16) -> u8 {
    let full_scale_log2 = u8::try_from(bits_per_sample.saturating_sub(1)).unwrap_or(u8::MAX);
    full_scale_log2.saturating_sub(step_log2_for(bits_per_sample))
}

fn frame_params_for(audio: &PcmAudio) -> Result<FrameParams, PipelineError> {
    Ok(FrameParams::new(
        CarrierTransform::BlockDct,
        BLOCK_SIZE_LOG2,
        relative_step_log2_for(audio.bits_per_sample()),
        ChannelLayout::BlockInterleaved,
    )?)
}

fn block_config() -> Result<BlockDctConfig, PipelineError> {
    Ok(BlockDctConfig::rectangular(BLOCK_SIZE)?)
}

/// Computes the format version 2 capacity of `audio`.
pub fn capacity(audio: &PcmAudio) -> Result<Capacity, PipelineError> {
    let channels = usize::from(audio.channels());
    let frames = audio.samples().len() / channels;
    let blocks_per_channel = frames / BLOCK_SIZE;
    let coefficient_bits = blocks_per_channel
        .checked_mul(channels)
        .and_then(|blocks| blocks.checked_mul(BITS_PER_BLOCK))
        .ok_or(PipelineError::SizeOverflow)?;
    let max_user_bytes = (coefficient_bits / 8)
        .saturating_sub(TOTAL_OVERHEAD_BYTES)
        .min(u32::MAX as usize - crypto::MIN_CONTAINER_LEN);
    Ok(Capacity {
        channels,
        blocks_per_channel,
        coefficient_bits,
        step: step_for(audio.bits_per_sample()),
        frame_overhead_bytes: FRAME_OVERHEAD_BYTES,
        crypto_overhead_bytes: crypto::MIN_CONTAINER_LEN,
        max_user_bytes,
    })
}

/// Encrypts `data` and embeds it in `audio` (format version 2).
///
/// The result is verified by re-extracting the frame from the integer PCM
/// samples; a payload that would not survive is reported as an error.
pub fn encode(audio: &PcmAudio, data: &[u8], password: &[u8]) -> Result<Encoded, PipelineError> {
    let capacity = capacity(audio)?;
    if data.len() > capacity.max_user_bytes {
        return Err(PipelineError::CapacityExceeded {
            requested: data.len(),
            available: capacity.max_user_bytes,
        });
    }
    if password.is_empty() {
        return Err(PipelineError::EmptyPassword);
    }

    let container = crypto::encrypt(data, password)?;
    let frame = EmbeddedFrame::new(frame_params_for(audio)?, container)?;
    let frame_bytes = frame.encode()?;
    let bits = bytes_to_bits(&frame_bytes)?;
    if bits.len() > capacity.coefficient_bits {
        return Err(PipelineError::CapacityExceeded {
            requested: data.len(),
            available: capacity.max_user_bytes,
        });
    }

    let config = block_config()?;
    let channel_count = usize::from(audio.channels());
    let frames = audio.samples().len() / channel_count;
    let per_channel_bits = distribute_bits(&bits, channel_count, BITS_PER_BLOCK);

    // Only the leading blocks that carry bits are transformed. Every other
    // sample is copied unchanged, which keeps the cost proportional to the
    // payload size instead of the file length.
    let (minimum, maximum) = pcm_range(audio.bits_per_sample());
    let mut output = copy_samples(audio.samples())?;
    let mut clipped = 0usize;
    let mut peak = 0.0_f64;
    for (channel, channel_bits) in per_channel_bits.iter().enumerate() {
        let prefix_frames = channel_bits
            .len()
            .div_ceil(BITS_PER_BLOCK)
            .saturating_mul(BLOCK_SIZE)
            .min(frames);
        if prefix_frames == 0 {
            continue;
        }
        let samples = channel_prefix(audio, channel, prefix_frames);
        let stego = embed_bits(&samples, channel_bits, config, capacity.step)?;
        for (frame, value) in stego.iter().enumerate() {
            if !value.is_finite() {
                return Err(PipelineError::VerificationFailed);
            }
            peak = peak.max(value.abs());
            let rounded = value.round();
            let bounded = rounded.clamp(minimum, maximum);
            if bounded != rounded {
                clipped += 1;
            }
            // `bounded` is integral and inside the range of the bit depth.
            output[frame * channel_count + channel] = bounded as i32;
        }
    }
    let stego_audio = PcmAudio::new(
        audio.channels(),
        audio.sample_rate(),
        audio.bits_per_sample(),
        output,
    )?;

    let verified = matches!(read_v2(&stego_audio), Ok(Some(ref read)) if *read == frame);
    if !verified {
        if clipped > 0 {
            return Err(PipelineError::Clipping {
                clipped,
                reduction_db: (20.0 * (peak / maximum).log10()).max(0.1),
            });
        }
        return Err(PipelineError::VerificationFailed);
    }

    Ok(Encoded {
        audio: stego_audio,
        clipped,
        embedded_bits: bits.len(),
        capacity,
    })
}

/// Finds the encrypted container embedded in `audio`.
///
/// Format version 2 is tried first, then version 1. No password is needed,
/// so a missing payload is reported before any key derivation.
pub fn extract_embedded(audio: &PcmAudio) -> Result<Embedded, PipelineError> {
    if let Some(frame) = read_v2(audio)? {
        return Ok(Embedded {
            format_version: 2,
            container: frame.into_data(),
        });
    }
    if let Some(payload) = read_v1(audio)? {
        return Ok(Embedded {
            format_version: 1,
            container: payload.data().to_vec(),
        });
    }
    Err(PipelineError::NoPayload)
}

/// Extracts and decrypts the user data embedded in `audio`.
pub fn decode(audio: &PcmAudio, password: &[u8]) -> Result<Vec<u8>, PipelineError> {
    extract_embedded(audio)?.decrypt(password)
}

/// Extracts the first `wanted` coefficient bits in format version 2 order
/// (frame header included), without decoding them.
///
/// Fewer bits are returned when the file is too short. This is a measurement
/// helper for the robustness laboratory: it reads the parity of the QIM
/// lattice whether or not a payload is present.
pub fn extract_v2_bits(audio: &PcmAudio, wanted: usize) -> Result<Vec<u8>, PipelineError> {
    let mut bits = read_v2_bits(
        audio,
        block_config()?,
        step_for(audio.bits_per_sample()),
        wanted,
    )?;
    bits.truncate(wanted);
    Ok(bits)
}

/// Reads a version 2 frame. Returns `Ok(None)` when no version 2 header is
/// present, so that the caller can try version 1.
///
/// Only the blocks holding the header, then the blocks holding the declared
/// frame, are analysed.
fn read_v2(audio: &PcmAudio) -> Result<Option<EmbeddedFrame>, PipelineError> {
    let config = block_config()?;
    let step = step_for(audio.bits_per_sample());

    let header_bits = FRAME_HEADER_LEN * 8;
    let bits = read_v2_bits(audio, config, step, header_bits)?;
    if bits.len() < header_bits {
        return Ok(None);
    }
    let header = bits_to_bytes(&bits[..header_bits])?;
    if EmbeddedFrame::peek_version(&header) != Some(FRAME_VERSION) {
        return Ok(None);
    }

    let (params, data_len) = EmbeddedFrame::validate_header(&header)?;
    let expected = frame_params_for(audio)?;
    if params != expected {
        return Err(PipelineError::ParameterMismatch(format!(
            "file uses {params:?}, this decoder reads {expected:?} for {}-bit PCM",
            audio.bits_per_sample()
        )));
    }

    let needed_bits = EmbeddedFrame::encoded_len_for(data_len)
        .and_then(|bytes| bytes.checked_mul(8))
        .ok_or(PipelineError::SizeOverflow)?;
    let bits = read_v2_bits(audio, config, step, needed_bits)?;
    if needed_bits > bits.len() {
        return Err(PipelineError::Stego(StegoError::TruncatedPayload));
    }
    let frame_bytes = bits_to_bytes(&bits[..needed_bits])?;
    Ok(Some(EmbeddedFrame::decode(&frame_bytes)?))
}

/// Extracts the first `wanted` bits in version 2 order, or every available
/// bit if the file is shorter.
fn read_v2_bits(
    audio: &PcmAudio,
    config: BlockDctConfig,
    step: f64,
    wanted: usize,
) -> Result<Vec<u8>, PipelineError> {
    let channel_count = usize::from(audio.channels());
    let frames = audio.samples().len() / channel_count;
    let blocks_per_channel = wanted.div_ceil(BITS_PER_BLOCK).div_ceil(channel_count);
    let prefix_frames = blocks_per_channel.saturating_mul(BLOCK_SIZE).min(frames);
    let mut per_channel = Vec::with_capacity(channel_count);
    for channel in 0..channel_count {
        let samples = channel_prefix(audio, channel, prefix_frames);
        per_channel.push(extract_bits(&samples, config, step)?);
    }
    Ok(gather_bits(&per_channel, BITS_PER_BLOCK))
}

/// Reads a version 1 payload (interleaved samples, `Q = 16`), analysing only
/// the blocks holding the header, then the blocks holding the payload.
fn read_v1(audio: &PcmAudio) -> Result<Option<TestPayload>, PipelineError> {
    let config = block_config()?;
    let samples = audio.samples();

    let header_bits = V1_HEADER_LEN * 8;
    let bits = read_v1_bits(samples, config, header_bits)?;
    if bits.len() < header_bits {
        return Ok(None);
    }
    let header = bits_to_bytes(&bits[..header_bits])?;
    if EmbeddedFrame::peek_version(&header) != Some(1) {
        return Ok(None);
    }
    let (_, data_len) = TestPayload::validate_header(&header)?;

    let needed_bits = data_len
        .checked_add(V1_OVERHEAD_BYTES)
        .and_then(|bytes| bytes.checked_mul(8))
        .ok_or(PipelineError::SizeOverflow)?;
    let bits = read_v1_bits(samples, config, needed_bits)?;
    if needed_bits > bits.len() {
        return Err(PipelineError::Stego(StegoError::TruncatedPayload));
    }
    let payload_bytes = bits_to_bytes(&bits[..needed_bits])?;
    Ok(Some(TestPayload::decode(&payload_bytes)?))
}

fn read_v1_bits(
    samples: &[i32],
    config: BlockDctConfig,
    wanted: usize,
) -> Result<Vec<u8>, PipelineError> {
    let prefix = wanted
        .div_ceil(BITS_PER_BLOCK)
        .saturating_mul(BLOCK_SIZE)
        .min(samples.len());
    let converted: Vec<f64> = samples[..prefix].iter().map(|s| f64::from(*s)).collect();
    Ok(extract_bits(&converted, config, QUANTIZATION_STEP)?)
}

/// Inclusive PCM range of a bit depth, as `f64`.
fn pcm_range(bits_per_sample: u16) -> (f64, f64) {
    let half = 1_i64 << (bits_per_sample.clamp(1, 32) - 1);
    (-half as f64, (half - 1) as f64)
}

/// Copies the interleaved samples, reporting allocation failure.
fn copy_samples(samples: &[i32]) -> Result<Vec<i32>, PipelineError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(samples.len())
        .map_err(|source| DspError::Allocation {
            count: samples.len(),
            source,
        })?;
    output.extend_from_slice(samples);
    Ok(output)
}

/// First `frames` samples of one channel, as `f64`.
fn channel_prefix(audio: &PcmAudio, channel: usize, frames: usize) -> Vec<f64> {
    audio
        .samples()
        .iter()
        .skip(channel)
        .step_by(usize::from(audio.channels()))
        .take(frames)
        .map(|sample| f64::from(*sample))
        .collect()
}

/// Splits a bit stream into per-channel streams: chunk `i` of
/// `bits_per_block` bits goes to channel `i % channels`.
pub(crate) fn distribute_bits(bits: &[u8], channels: usize, bits_per_block: usize) -> Vec<Vec<u8>> {
    let mut output = vec![Vec::new(); channels.max(1)];
    for (index, chunk) in bits.chunks(bits_per_block.max(1)).enumerate() {
        output[index % channels.max(1)].extend_from_slice(chunk);
    }
    output
}

/// Inverse of [`distribute_bits`] for complete blocks: block `b` of every
/// channel, in channel order, then block `b + 1`.
pub(crate) fn gather_bits(per_channel: &[Vec<u8>], bits_per_block: usize) -> Vec<u8> {
    let bits_per_block = bits_per_block.max(1);
    let blocks = per_channel
        .iter()
        .map(|bits| bits.len() / bits_per_block)
        .min()
        .unwrap_or(0);
    let mut output = Vec::with_capacity(blocks * bits_per_block * per_channel.len());
    for block in 0..blocks {
        let range = block * bits_per_block..(block + 1) * bits_per_block;
        for channel in per_channel {
            output.extend_from_slice(&channel[range.clone()]);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio(channels: u16, bits: u16, frames: usize, amplitude: f64) -> PcmAudio {
        let samples: Vec<f64> = (0..frames * usize::from(channels))
            .map(|n| {
                let n = n as f64;
                amplitude * ((0.1 * n).sin() * 0.8 + (0.037 * n).cos() * 0.2)
            })
            .collect();
        PcmAudio::from_f64_samples(channels, 44_100, bits, &samples).expect("valid audio")
    }

    #[test]
    fn step_is_relative_to_full_scale_with_a_floor() {
        assert_eq!(step_for(8), 16.0);
        assert_eq!(step_for(16), 16.0);
        assert_eq!(step_for(24), 4096.0);
        assert_eq!(step_for(32), 1_048_576.0);
        assert_eq!(relative_step_log2_for(16), 11);
        assert_eq!(relative_step_log2_for(24), 11);
        assert_eq!(relative_step_log2_for(8), 3);
    }

    #[test]
    fn bit_distribution_round_trips_over_complete_blocks() {
        let bits: Vec<u8> = (0..4 * 3 * 2).map(|i| (i % 3 == 0) as u8).collect();
        let split = distribute_bits(&bits, 2, 3);
        assert_eq!(
            split[0],
            [&bits[0..3], &bits[6..9], &bits[12..15], &bits[18..21]].concat()
        );
        assert_eq!(gather_bits(&split, 3), bits);
    }

    #[test]
    fn capacity_counts_complete_blocks_per_channel() {
        let stereo = audio(2, 16, 64 * 10 + 5, 1000.0);
        let capacity = capacity(&stereo).expect("capacity");
        assert_eq!(capacity.blocks_per_channel, 10);
        assert_eq!(capacity.coefficient_bits, 2 * 10 * 63);
        assert_eq!(
            capacity.max_user_bytes,
            2 * 10 * 63 / 8 - TOTAL_OVERHEAD_BYTES
        );
    }

    #[test]
    fn mono_and_stereo_round_trip_at_full_capacity() {
        for channels in [1, 2] {
            let input = audio(channels, 16, 64 * 40 + 17, 3000.0);
            let max = capacity(&input).expect("capacity").max_user_bytes;
            let data: Vec<u8> = (0..max).map(|i| (i * 7) as u8).collect();
            let encoded = encode(&input, &data, b"pw").expect("encode");
            assert_eq!(decode(&encoded.audio, b"pw").expect("decode"), data);
            assert!(matches!(
                encode(&input, &vec![0; max + 1], b"pw"),
                Err(PipelineError::CapacityExceeded { .. })
            ));
        }
    }

    #[test]
    fn stereo_payload_starts_in_both_channels() {
        // With per-channel blocks, a short payload only touches the first
        // blocks of each channel; the tail of the file is left untouched.
        let input = audio(2, 16, 64 * 40, 3000.0);
        let encoded = encode(&input, b"short", b"pw").expect("encode");
        let changed_frames: Vec<usize> = input
            .samples()
            .iter()
            .zip(encoded.audio.samples())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(index, _)| index / 2)
            .collect();
        let first_block_changes = (0..64).any(|frame| {
            input.samples()[frame * 2] != encoded.audio.samples()[frame * 2]
                && input.samples()[frame * 2 + 1] != encoded.audio.samples()[frame * 2 + 1]
        });
        assert!(
            first_block_changes,
            "block 0 of both channels must carry bits"
        );
        // 5 + 92 bytes = 776 bits = 13 blocks: 7 in the left channel, 6 in the
        // right channel. Nothing after block 7 may change.
        assert!(changed_frames.iter().all(|&frame| frame < 7 * 64));
    }

    #[test]
    fn version_2_survives_24_to_16_bit_conversion() {
        let input = audio(2, 24, 64 * 40, 2_000_000.0);
        let encoded = encode(&input, b"bit depth", b"pw").expect("encode");
        let converted: Vec<f64> = encoded
            .audio
            .samples()
            .iter()
            .map(|sample| (f64::from(*sample) / 256.0).round())
            .collect();
        let converted =
            PcmAudio::from_f64_samples(2, 44_100, 16, &converted).expect("16-bit audio");
        assert_eq!(decode(&converted, b"pw").expect("decode"), b"bit depth");
    }

    #[test]
    fn plain_audio_has_no_payload_and_wrong_password_fails() {
        let input = audio(1, 16, 64 * 40, 3000.0);
        assert!(matches!(
            extract_embedded(&input),
            Err(PipelineError::NoPayload)
        ));
        let encoded = encode(&input, b"secret", b"pw").expect("encode");
        let embedded = extract_embedded(&encoded.audio).expect("payload present");
        assert_eq!(embedded.format_version(), 2);
        assert!(matches!(
            embedded.decrypt(b"wrong"),
            Err(PipelineError::Crypto(CryptoError::Cipher))
        ));
    }

    #[test]
    fn clipping_is_reported_with_a_level_reduction() {
        let loud: Vec<i32> = (0..64 * 40)
            .map(|n| if (n / 7) % 2 == 0 { 32767 } else { -32768 })
            .collect();
        let input = PcmAudio::new(1, 44_100, 16, loud).expect("valid audio");
        match encode(&input, b"x", b"pw") {
            Err(PipelineError::Clipping {
                clipped,
                reduction_db,
            }) => {
                assert!(clipped > 0);
                assert!(reduction_db > 0.0);
            }
            other => panic!("expected clipping error, got {other:?}"),
        }
    }
}
