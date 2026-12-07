//! Pure OTP logic (testable without HTTP): generation, hashing, verification.

use rand::Rng;
use sha2::{Digest, Sha256};

pub const CODE_LEN: usize = 6;
pub const CODE_TTL_SECS: i64 = 600;
pub const MAX_ATTEMPTS: i32 = 5;

pub fn generate_code() -> String {
    let mut rng = rand::rng();
    let mut code = String::with_capacity(CODE_LEN);
    for _ in 0..CODE_LEN {
        code.push(char::from(b'0' + rng.random_range(0..10u8)));
    }
    code
}

pub fn hash_code(code: &str, pepper: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(code.as_bytes());
    hasher.update(pepper.as_bytes());
    hex_encode(&hasher.finalize())
}

pub fn verify_code(input: &str, expected_hash: &str, pepper: &str) -> bool {
    let input_hash = hash_code(input, pepper);
    constant_time_eq(input_hash.as_bytes(), expected_hash.as_bytes())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_a_6_chiffres() {
        let code = generate_code();
        assert_eq!(code.len(), CODE_LEN);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn hash_est_deterministe_et_sale() {
        let h1 = hash_code("123456", "pepper");
        let h2 = hash_code("123456", "pepper");
        assert_eq!(h1, h2);
        assert_ne!(h1, hash_code("123456", "other"));
        assert_ne!(h1, hash_code("654321", "pepper"));
    }

    #[test]
    fn verify_accepte_le_bon_code() {
        let hash = hash_code("123456", "pepper");
        assert!(verify_code("123456", &hash, "pepper"));
    }

    #[test]
    fn verify_rejette_le_mauvais_code() {
        let hash = hash_code("123456", "pepper");
        assert!(!verify_code("000000", &hash, "pepper"));
        assert!(!verify_code("12345", &hash, "pepper"));
    }
}
