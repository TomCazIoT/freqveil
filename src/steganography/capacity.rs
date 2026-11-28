use super::payload::OVERHEAD_BYTES;

/// Maximum payload length representable by the format's 32-bit length field.
pub const MAX_PAYLOAD_BYTES: usize = u32::MAX as usize;

/// Capacity available for a test payload.
///
/// The model assumes one bit per usable coefficient. It does not decide which
/// coefficients are usable; the caller provides that count. The overhead is the
/// fixed header and checksum of the test payload format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PayloadCapacity {
    coefficient_bits: usize,
}

impl PayloadCapacity {
    pub const fn from_coefficient_bits(coefficient_bits: usize) -> Self {
        Self { coefficient_bits }
    }

    /// Number of coefficient bits available for embedding.
    pub const fn coefficient_bits(&self) -> usize {
        self.coefficient_bits
    }

    /// Bits reserved for the payload header and checksum.
    pub const fn overhead_bits(&self) -> usize {
        OVERHEAD_BYTES * 8
    }

    /// Bits left for payload data after the format overhead.
    pub const fn net_bits(&self) -> usize {
        self.coefficient_bits.saturating_sub(self.overhead_bits())
    }

    /// Whole payload bytes that fit after the format overhead.
    pub const fn payload_bytes(&self) -> usize {
        let bytes = self.net_bits() / 8;
        if bytes > MAX_PAYLOAD_BYTES {
            MAX_PAYLOAD_BYTES
        } else {
            bytes
        }
    }

    /// Bits required to encode a payload of `payload_bytes` data bytes.
    pub const fn required_bits(payload_bytes: usize) -> Option<usize> {
        match payload_bytes.checked_add(OVERHEAD_BYTES) {
            Some(total) => total.checked_mul(8),
            None => None,
        }
    }

    /// Returns whether a payload of `payload_bytes` data bytes fits.
    pub fn can_hold(&self, payload_bytes: usize) -> bool {
        if payload_bytes > MAX_PAYLOAD_BYTES {
            return false;
        }
        Self::required_bits(payload_bytes).is_some_and(|required| required <= self.coefficient_bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_subtracts_the_format_overhead() {
        let capacity = PayloadCapacity::from_coefficient_bits(OVERHEAD_BYTES * 8 + 8);
        assert_eq!(capacity.coefficient_bits(), OVERHEAD_BYTES * 8 + 8);
        assert_eq!(capacity.overhead_bits(), OVERHEAD_BYTES * 8);
        assert_eq!(capacity.net_bits(), 8);
        assert_eq!(capacity.payload_bytes(), 1);
    }

    #[test]
    fn capacity_is_zero_below_the_overhead() {
        let capacity = PayloadCapacity::from_coefficient_bits(OVERHEAD_BYTES * 8 - 1);
        assert_eq!(capacity.net_bits(), 0);
        assert_eq!(capacity.payload_bytes(), 0);
        assert!(!capacity.can_hold(0));
    }

    #[test]
    fn can_hold_checks_the_exact_bit_budget() {
        let capacity = PayloadCapacity::from_coefficient_bits(OVERHEAD_BYTES * 8 + 8);
        assert!(capacity.can_hold(1));
        assert!(!capacity.can_hold(2));
        assert_eq!(
            PayloadCapacity::required_bits(1),
            Some(OVERHEAD_BYTES * 8 + 8)
        );
    }
}
