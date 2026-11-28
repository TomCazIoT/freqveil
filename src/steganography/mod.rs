//! Payload framing, bit packing and capacity for steganography experiments.
//!
//! This module defines the test payload framing (`FVTP`), the QIM embedding in
//! block DCT or FFT coefficients and the capacity model. The CRC-32 detects
//! accidental corruption only; it is not a cryptographic authentication
//! mechanism. Confidentiality and authentication are provided by the
//! `crypto` container, which the CLI wraps inside the framing.

mod bits;
mod capacity;
mod embedding;
mod fft_embedding;
mod frame;
mod payload;

pub use bits::{bits_to_bytes, bytes_to_bits, BitError};
pub use capacity::{PayloadCapacity, MAX_PAYLOAD_BYTES};
pub use embedding::{
    embed, embed_bits, embedding_capacity, extract, extract_bits, StegoError, QUANTIZATION_STEP,
};
pub use fft_embedding::{
    fft_capacity, fft_embed, fft_extract, fft_extract_bits, FftStegoError, FFT_QUANTIZATION_STEP,
};
pub use frame::{
    CarrierTransform, ChannelLayout, EmbeddedFrame, FrameError, FrameParams, FRAME_HEADER_LEN,
    FRAME_OVERHEAD_BYTES, FRAME_VERSION,
};
pub use payload::{
    PayloadAlgorithm, PayloadError, TestPayload, FORMAT_VERSION, HEADER_LEN, MAGIC, OVERHEAD_BYTES,
};
