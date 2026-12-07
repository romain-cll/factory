//! At-rest encryption for secrets (AES-256-GCM). The master key lives neither in
//! the database nor in the repo: it is read from the environment when the API starts.
//! Blob format: `nonce (12 bytes) || ciphertext || GCM tag (16 bytes)`.

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Key, Nonce,
};

use crate::error::AppError;

/// Active key version: bumped on every master key rotation.
pub const KEY_VERSION: i32 = 1;

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// Master key for secret encryption (32 bytes). Never log or serialize it.
#[derive(Clone)]
pub struct MasterKey([u8; KEY_LEN]);

impl MasterKey {
    /// Builds a master key from 64 hexadecimal characters (32 bytes).
    ///
    /// # Errors
    /// Returns an error if the string is not exactly 64 hex characters.
    pub fn from_hex(hex_key: &str) -> Result<Self, AppError> {
        let bytes = hex::decode(hex_key.trim())
            .map_err(|_| AppError::Crypto("invalid master key: hex expected".to_string()))?;
        let bytes: [u8; KEY_LEN] = bytes.try_into().map_err(|_| {
            AppError::Crypto(format!("invalid master key: {KEY_LEN} bytes expected"))
        })?;
        Ok(Self(bytes))
    }

    /// Builds a master key from 32 already-loaded bytes.
    #[must_use]
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }
}

/// Encrypts `plaintext` and returns `nonce || ciphertext || tag`.
///
/// # Errors
/// Internal error if AEAD encryption fails.
pub fn encrypt(plaintext: &[u8], key: &MasterKey) -> Result<Vec<u8>, AppError> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key.0));
    let nonce_bytes: [u8; NONCE_LEN] = rand::random();
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|_| AppError::Crypto("AES-256-GCM encryption failed".to_string()))?;
    let mut blob = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ciphertext);
    Ok(blob)
}

/// Decrypts a blob produced by [`encrypt`].
///
/// # Errors
/// Error if the blob is too short or if GCM verification fails (wrong key or tampered data).
pub fn decrypt(blob: &[u8], key: &MasterKey) -> Result<Vec<u8>, AppError> {
    if blob.len() < NONCE_LEN + TAG_LEN {
        return Err(AppError::Crypto("encrypted blob too short".to_string()));
    }
    let (nonce_bytes, ciphertext) = blob.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key.0));
    cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| AppError::Crypto("decryption failed: wrong key or tampered data".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key() -> MasterKey {
        MasterKey::from_bytes([7u8; KEY_LEN])
    }

    #[test]
    fn round_trip() {
        let key = test_key();
        let plaintext = "sk-mistral-test".as_bytes();
        let blob = encrypt(plaintext, &key).unwrap();
        assert_ne!(&blob[NONCE_LEN..], plaintext);
        let back = decrypt(&blob, &key).unwrap();
        assert_eq!(back, plaintext);
    }

    #[test]
    fn nonce_unique_par_chiffrement() {
        let key = test_key();
        let a = encrypt(b"secret", &key).unwrap();
        let b = encrypt(b"secret", &key).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn mauvaise_cle_echoue() {
        let blob = encrypt(b"secret", &test_key()).unwrap();
        let autre = MasterKey::from_bytes([8u8; KEY_LEN]);
        assert!(decrypt(&blob, &autre).is_err());
    }

    #[test]
    fn blob_altere_echoue() {
        let key = test_key();
        let mut blob = encrypt(b"secret", &key).unwrap();
        let last = blob.len() - 1;
        blob[last] ^= 0x01;
        assert!(decrypt(&blob, &key).is_err());
    }

    #[test]
    fn blob_trop_court_echoue() {
        assert!(decrypt(&[0u8; 4], &test_key()).is_err());
    }

    #[test]
    fn from_hex_valide() {
        assert!(MasterKey::from_hex("abcd").is_err());
        assert!(MasterKey::from_hex(&"z".repeat(64)).is_err());
        assert!(MasterKey::from_hex(&"0123456789abcdef".repeat(4)).is_ok());
    }
}
