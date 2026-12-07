//! Local decoding (without signature verification) of the `exp` claim of a JWT.
//! Used by the client to refresh the token proactively, before it expires.
//! Cryptographic verification stays server-side (middleware `require_auth`).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

/// Extracts the `exp` claim (UNIX seconds) from a JWT payload, without verifying the signature.
/// Returns `None` if the token is malformed or has no `exp`.
#[must_use]
pub fn decode_exp(token: &str) -> Option<i64> {
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    value.get("exp")?.as_i64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_jwt(payload: &str) -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
        let body = URL_SAFE_NO_PAD.encode(payload);
        format!("{header}.{body}.signature")
    }

    #[test]
    fn decode_exp_valide() {
        let token = fake_jwt(r#"{"sub":"abc","exp":1900000000}"#);
        assert_eq!(decode_exp(&token), Some(1_900_000_000));
    }

    #[test]
    fn decode_sans_exp() {
        let token = fake_jwt(r#"{"sub":"abc"}"#);
        assert_eq!(decode_exp(&token), None);
    }

    #[test]
    fn decode_token_malforme() {
        assert_eq!(decode_exp("not-a-jwt"), None);
        assert_eq!(decode_exp("a.!!!.c"), None);
        assert_eq!(decode_exp(""), None);
    }
}
