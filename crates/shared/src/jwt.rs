//! Décodage local (sans vérification de signature) du claim `exp` d'un JWT.
//! Sert au client à refresher le token de manière proactive, avant expiration.
//! La vérification cryptographique reste côté serveur (middleware `require_auth`).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

/// Extrait le claim `exp` (secondes UNIX) du payload d'un JWT, sans vérifier la signature.
/// Retourne `None` si le token est malformé ou sans `exp`.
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
        assert_eq!(decode_exp("pas-un-jwt"), None);
        assert_eq!(decode_exp("a.!!!.c"), None);
        assert_eq!(decode_exp(""), None);
    }
}
