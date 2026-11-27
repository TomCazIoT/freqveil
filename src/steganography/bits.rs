use std::collections::TryReserveError;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum BitError {
    #[error("bit at index {index} has value {value}; expected 0 or 1")]
    InvalidBit { index: usize, value: u8 },
    #[error("bit length {0} is not a multiple of 8")]
    IncompleteByte(usize),
    #[error("bit length overflows the address space")]
    SizeOverflow,
    #[error("could not reserve memory for {count} bits: {source}")]
    Allocation {
        count: usize,
        #[source]
        source: TryReserveError,
    },
}

/// Expands bytes into individual bits, most significant bit first.
pub fn bytes_to_bits(bytes: &[u8]) -> Result<Vec<u8>, BitError> {
    let bit_count = bytes.len().checked_mul(8).ok_or(BitError::SizeOverflow)?;
    let mut bits = Vec::new();
    bits.try_reserve_exact(bit_count)
        .map_err(|source| BitError::Allocation {
            count: bit_count,
            source,
        })?;

    for byte in bytes {
        for shift in (0..8).rev() {
            bits.push((byte >> shift) & 1);
        }
    }
    Ok(bits)
}

/// Packs bits into bytes, most significant bit first.
///
/// Every bit must be `0` or `1` and the bit count must be a multiple of eight.
pub fn bits_to_bytes(bits: &[u8]) -> Result<Vec<u8>, BitError> {
    if !bits.len().is_multiple_of(8) {
        return Err(BitError::IncompleteByte(bits.len()));
    }

    let byte_count = bits.len() / 8;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(byte_count)
        .map_err(|source| BitError::Allocation {
            count: byte_count,
            source,
        })?;
    bytes.resize(byte_count, 0);

    for (index, bit) in bits.iter().enumerate() {
        match *bit {
            0 => {}
            1 => bytes[index / 8] |= 1 << (7 - index % 8),
            value => {
                return Err(BitError::InvalidBit { index, value });
            }
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_expanded_most_significant_bit_first() {
        let bits = bytes_to_bits(&[0b1010_0001, 0b0000_0010]).expect("valid bytes");
        assert_eq!(bits, vec![1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0]);
    }

    #[test]
    fn every_byte_value_round_trips() {
        let bytes: Vec<u8> = (0..=u8::MAX).collect();
        let bits = bytes_to_bits(&bytes).expect("valid bytes");
        let decoded = bits_to_bytes(&bits).expect("valid bits");
        assert_eq!(decoded, bytes);
    }

    #[test]
    fn rejects_invalid_bits_and_incomplete_bytes() {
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
    fn empty_input_round_trips() {
        let bits = bytes_to_bits(&[]).expect("valid empty input");
        assert!(bits.is_empty());
        let bytes = bits_to_bytes(&bits).expect("valid empty bits");
        assert!(bytes.is_empty());
    }
}
