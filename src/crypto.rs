//! Cryptographic payload container.
//!
//! The container uses Argon2id to derive a 256-bit key and AES-256-GCM to
//! encrypt and authenticate the payload. The Argon2 parameters, salt and
//! nonce are stored in the container header and are included as associated
//! data, so modifying them causes decryption to fail.
//!
//! The derived key is held in a [`Zeroizing`] buffer and the AES and Argon2
//! internal states are wiped on drop (crate feature `zeroize`). Plaintexts
//! returned to the caller are not wiped here: callers that hold secrets should
//! wrap them in [`Zeroizing`] themselves.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::Aes256Gcm;
use argon2::{Algorithm, Argon2, Params, Version};
use getrandom::fill;
use thiserror::Error;
use zeroize::Zeroizing;

/// Magic bytes identifying the encrypted container.
pub const MAGIC: [u8; 4] = *b"FVCR";
/// Current container format version.
pub const FORMAT_VERSION: u8 = 1;
/// Identifier for Argon2id.
pub const KDF_ARGON2ID: u8 = 0;
/// Identifier for AES-256-GCM.
pub const CIPHER_AES_256_GCM: u8 = 0;
/// Container header length.
pub const HEADER_LEN: usize = 56;
/// Salt length.
pub const SALT_LEN: usize = 16;
/// Nonce length.
pub const NONCE_LEN: usize = 12;
/// AES-GCM authentication tag length.
pub const TAG_LEN: usize = 16;
/// Minimum container length: header plus tag.
pub const MIN_CONTAINER_LEN: usize = HEADER_LEN + TAG_LEN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CryptoParams {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for CryptoParams {
    fn default() -> Self {
        Self {
            m_cost: Params::DEFAULT_M_COST,
            t_cost: Params::DEFAULT_T_COST,
            p_cost: Params::DEFAULT_P_COST,
        }
    }
}

impl CryptoParams {
    /// Upper bound for memory cost, in KiB.
    pub const MAX_M_COST: u32 = 256 * 1024;
    /// Upper bound for the time cost.
    pub const MAX_T_COST: u32 = 10;
    /// Upper bound for parallelism.
    pub const MAX_P_COST: u32 = 16;

    pub fn new(m_cost: u32, t_cost: u32, p_cost: u32) -> Result<Self, CryptoError> {
        let params = Self {
            m_cost,
            t_cost,
            p_cost,
        };
        params.validate()?;
        Ok(params)
    }

    pub fn validate(&self) -> Result<(), CryptoError> {
        if self.m_cost > Self::MAX_M_COST {
            return Err(CryptoError::InvalidParams(argon2::Error::MemoryTooMuch));
        }
        if self.t_cost == 0 || self.t_cost > Self::MAX_T_COST {
            return Err(CryptoError::InvalidParams(argon2::Error::TimeTooSmall));
        }
        if self.p_cost == 0 || self.p_cost > Self::MAX_P_COST {
            return Err(CryptoError::InvalidParams(argon2::Error::ThreadsTooFew));
        }

        Params::new(self.m_cost, self.t_cost, self.p_cost, Some(32))
            .map_err(CryptoError::InvalidParams)?;
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("container is too short: expected at least {minimum} bytes, got {actual}")]
    TooShort { actual: usize, minimum: usize },
    #[error("invalid container magic")]
    InvalidMagic,
    #[error("unsupported container version {0}")]
    UnsupportedVersion(u8),
    #[error("unsupported key derivation function id {0}")]
    UnsupportedKdf(u8),
    #[error("unsupported cipher id {0}")]
    UnsupportedCipher(u8),
    #[error("reserved container field must be zero")]
    ReservedField,
    #[error(
        "ciphertext length mismatch: header declares {declared} bytes, container has {actual}"
    )]
    LengthMismatch { declared: u64, actual: usize },
    #[error("invalid Argon2 parameters: {0}")]
    InvalidParams(argon2::Error),
    #[error("Argon2 key derivation failed: {0}")]
    KeyDerivation(argon2::Error),
    #[error("decryption failed: wrong password or corrupted data")]
    Cipher,
    #[error("random number generation failed: {0}")]
    Random(#[from] getrandom::Error),
    #[error("container size overflows the address space")]
    SizeOverflow,
    #[error("could not reserve memory for {count} container bytes: {source}")]
    Allocation {
        count: usize,
        #[source]
        source: std::collections::TryReserveError,
    },
}

fn derive_key(
    password: &[u8],
    salt: &[u8; SALT_LEN],
    params: CryptoParams,
) -> Result<Zeroizing<[u8; 32]>, CryptoError> {
    params.validate()?;
    let argon_params = Params::new(params.m_cost, params.t_cost, params.p_cost, Some(32))
        .map_err(CryptoError::InvalidParams)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);

    let mut key = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(password, salt, key.as_mut())
        .map_err(CryptoError::KeyDerivation)?;
    Ok(key)
}

fn build_header(
    params: CryptoParams,
    salt: &[u8; SALT_LEN],
    nonce: &[u8; NONCE_LEN],
    ciphertext_len: u64,
) -> [u8; HEADER_LEN] {
    let mut header = [0u8; HEADER_LEN];
    header[0..4].copy_from_slice(&MAGIC);
    header[4] = FORMAT_VERSION;
    header[5] = KDF_ARGON2ID;
    header[6] = CIPHER_AES_256_GCM;
    header[7] = 0;
    header[8..12].copy_from_slice(&params.m_cost.to_le_bytes());
    header[12..16].copy_from_slice(&params.t_cost.to_le_bytes());
    header[16..20].copy_from_slice(&params.p_cost.to_le_bytes());
    header[20..36].copy_from_slice(salt);
    header[36..48].copy_from_slice(nonce);
    header[48..56].copy_from_slice(&ciphertext_len.to_le_bytes());
    header
}

/// Builds the cipher directly from the key bytes, so that no extra copy of
/// the key outlives this call (the cipher wipes its key schedule on drop).
fn cipher_from_key(key: &[u8; 32]) -> Result<Aes256Gcm, CryptoError> {
    Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::Cipher)
}

fn nonce_from_bytes(bytes: &[u8; 12]) -> aes_gcm::Nonce<aes_gcm::aead::consts::U12> {
    let mut nonce = aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::default();
    nonce.copy_from_slice(bytes);
    nonce
}

/// Encrypts `plaintext` with a password-derived key.
pub fn encrypt(plaintext: &[u8], password: &[u8]) -> Result<Vec<u8>, CryptoError> {
    encrypt_with_params(plaintext, password, CryptoParams::default())
}

/// Encrypts `plaintext` with explicit Argon2 parameters.
pub fn encrypt_with_params(
    plaintext: &[u8],
    password: &[u8],
    params: CryptoParams,
) -> Result<Vec<u8>, CryptoError> {
    params.validate()?;

    let mut salt = [0u8; SALT_LEN];
    fill(&mut salt)?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    fill(&mut nonce_bytes)?;

    let ciphertext_len = plaintext
        .len()
        .checked_add(TAG_LEN)
        .ok_or(CryptoError::SizeOverflow)?;
    let header = build_header(params, &salt, &nonce_bytes, ciphertext_len as u64);

    let key = derive_key(password, &salt, params)?;
    let cipher = cipher_from_key(&key)?;
    let nonce = nonce_from_bytes(&nonce_bytes);

    let payload = Payload {
        msg: plaintext,
        aad: &header,
    };
    let ciphertext = cipher
        .encrypt(&nonce, payload)
        .map_err(|_| CryptoError::Cipher)?;

    let total = HEADER_LEN
        .checked_add(ciphertext.len())
        .ok_or(CryptoError::SizeOverflow)?;
    let mut container = Vec::new();
    container
        .try_reserve_exact(total)
        .map_err(|source| CryptoError::Allocation {
            count: total,
            source,
        })?;
    container.extend_from_slice(&header);
    container.extend_from_slice(&ciphertext);
    Ok(container)
}

/// Decrypts a container and returns the plaintext.
pub fn decrypt(container: &[u8], password: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if container.len() < MIN_CONTAINER_LEN {
        return Err(CryptoError::TooShort {
            actual: container.len(),
            minimum: MIN_CONTAINER_LEN,
        });
    }
    if container[..4] != MAGIC {
        return Err(CryptoError::InvalidMagic);
    }
    let version = container[4];
    if version != FORMAT_VERSION {
        return Err(CryptoError::UnsupportedVersion(version));
    }
    let kdf = container[5];
    if kdf != KDF_ARGON2ID {
        return Err(CryptoError::UnsupportedKdf(kdf));
    }
    let cipher_id = container[6];
    if cipher_id != CIPHER_AES_256_GCM {
        return Err(CryptoError::UnsupportedCipher(cipher_id));
    }
    if container[7] != 0 {
        return Err(CryptoError::ReservedField);
    }

    let m_cost = u32::from_le_bytes([container[8], container[9], container[10], container[11]]);
    let t_cost = u32::from_le_bytes([container[12], container[13], container[14], container[15]]);
    let p_cost = u32::from_le_bytes([container[16], container[17], container[18], container[19]]);
    let params = CryptoParams::new(m_cost, t_cost, p_cost)?;

    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&container[20..36]);
    let mut nonce_bytes = [0u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(&container[36..48]);
    let declared_len = u64::from_le_bytes([
        container[48],
        container[49],
        container[50],
        container[51],
        container[52],
        container[53],
        container[54],
        container[55],
    ]);
    let ciphertext = &container[HEADER_LEN..];
    if declared_len != ciphertext.len() as u64 {
        return Err(CryptoError::LengthMismatch {
            declared: declared_len,
            actual: ciphertext.len(),
        });
    }

    let key = derive_key(password, &salt, params)?;
    let cipher = cipher_from_key(&key)?;
    let nonce = nonce_from_bytes(&nonce_bytes);

    let plaintext = cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ciphertext,
                aad: &container[..HEADER_LEN],
            },
        )
        .map_err(|_| CryptoError::Cipher)?;
    Ok(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_derives_a_known_vector() {
        let params = Params::new(65536, 2, 1, Some(32)).expect("valid params");
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut output = [0u8; 32];
        argon
            .hash_password_into(b"password", b"somesalt", &mut output)
            .expect("known vector should hash");

        let expected = [
            0x09, 0x31, 0x61, 0x15, 0xd5, 0xcf, 0x24, 0xed, 0x5a, 0x15, 0xa3, 0x1a, 0x3b, 0xa3,
            0x26, 0xe5, 0xcf, 0x32, 0xed, 0xc2, 0x47, 0x02, 0x98, 0x7c, 0x02, 0xb6, 0x56, 0x6f,
            0x61, 0x91, 0x3c, 0xf7,
        ];
        assert_eq!(output, expected);
    }

    #[test]
    fn aes_256_gcm_matches_a_nist_vector() {
        let key_bytes = [
            0xb5, 0x2c, 0x50, 0x5a, 0x37, 0xd7, 0x8e, 0xda, 0x5d, 0xd3, 0x4f, 0x20, 0xc2, 0x25,
            0x40, 0xea, 0x1b, 0x58, 0x96, 0x3c, 0xf8, 0xe5, 0xbf, 0x8f, 0xfa, 0x85, 0xf9, 0xf2,
            0x49, 0x25, 0x05, 0xb4,
        ];
        let nonce_bytes = [
            0x51, 0x6c, 0x33, 0x92, 0x9d, 0xf5, 0xa3, 0x28, 0x4f, 0xf4, 0x63, 0xd7,
        ];
        let expected_tag = [
            0xbd, 0xc1, 0xac, 0x88, 0x4d, 0x33, 0x24, 0x57, 0xa1, 0xd2, 0x66, 0x4f, 0x16, 0x8c,
            0x76, 0xf0,
        ];

        let cipher = cipher_from_key(&key_bytes).expect("32-byte key");
        let nonce = nonce_from_bytes(&nonce_bytes);

        let ciphertext = cipher
            .encrypt(&nonce, b"".as_slice())
            .expect("NIST vector should encrypt");
        assert_eq!(ciphertext, expected_tag);
    }

    #[test]
    fn container_round_trips_plaintext() {
        let params = CryptoParams::new(19 * 1024, 2, 1).expect("valid params");
        let plaintext = b"secret payload bytes";
        let password = b"correct horse battery staple";

        let container =
            encrypt_with_params(plaintext, password, params).expect("encryption should succeed");
        let decrypted = decrypt(&container, password).expect("decryption should succeed");
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn wrong_password_or_tampering_fail() {
        let params = CryptoParams::new(19 * 1024, 2, 1).expect("valid params");
        let plaintext = b"secret payload bytes";
        let password = b"correct horse battery staple";

        let container =
            encrypt_with_params(plaintext, password, params).expect("encryption should succeed");

        assert!(decrypt(&container, b"wrong password").is_err());

        let mut tampered = container.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(decrypt(&tampered, password).is_err());

        let mut bad_aad = container.clone();
        bad_aad[8] ^= 0x01;
        assert!(decrypt(&bad_aad, password).is_err());
    }

    #[test]
    fn container_rejects_invalid_headers() {
        let container = encrypt(b"data", b"password").expect("encryption should succeed");

        assert!(matches!(
            decrypt(&[], b"password"),
            Err(CryptoError::TooShort { .. })
        ));
        assert!(matches!(
            decrypt(&[0u8; MIN_CONTAINER_LEN], b"password"),
            Err(CryptoError::InvalidMagic)
        ));

        let mut bad_version = container.clone();
        bad_version[4] = 2;
        assert!(matches!(
            decrypt(&bad_version, b"password"),
            Err(CryptoError::UnsupportedVersion(2))
        ));

        let mut bad_kdf = container.clone();
        bad_kdf[5] = 1;
        assert!(matches!(
            decrypt(&bad_kdf, b"password"),
            Err(CryptoError::UnsupportedKdf(1))
        ));

        let mut bad_cipher = container.clone();
        bad_cipher[6] = 1;
        assert!(matches!(
            decrypt(&bad_cipher, b"password"),
            Err(CryptoError::UnsupportedCipher(1))
        ));

        let mut bad_reserved = container.clone();
        bad_reserved[7] = 1;
        assert!(matches!(
            decrypt(&bad_reserved, b"password"),
            Err(CryptoError::ReservedField)
        ));

        let mut bad_length = container.clone();
        bad_length[48] ^= 0x01;
        assert!(matches!(
            decrypt(&bad_length, b"password"),
            Err(CryptoError::LengthMismatch { .. })
        ));
    }

    #[test]
    fn params_are_bounded() {
        assert!(CryptoParams::new(0, 2, 1).is_err());
        assert!(CryptoParams::new(19 * 1024, 0, 1).is_err());
        assert!(CryptoParams::new(19 * 1024, 2, 0).is_err());
        assert!(CryptoParams::new(CryptoParams::MAX_M_COST + 1, 2, 1).is_err());
        assert!(CryptoParams::new(19 * 1024, CryptoParams::MAX_T_COST + 1, 1).is_err());
        assert!(CryptoParams::new(19 * 1024, 2, CryptoParams::MAX_P_COST + 1).is_err());
        assert!(CryptoParams::default().validate().is_ok());
    }
}
