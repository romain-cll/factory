//! Typed application errors. Never `unwrap` outside tests.
//!
//! Wire format: `{"error": {"code": "...", "detail": "..."}}`. `code` is a stable,
//! machine-readable identifier (see [`codes`]) that clients translate; `detail` is a
//! human-readable English message for logs/tests/fallback and must never contain a
//! secret value.

use std::borrow::Cow;

use thiserror::Error;

/// Stable machine-readable error codes, shared by API (emits) and desktop (translates).
pub mod codes {
    pub const DATABASE: &str = "database";
    pub const CONFIG: &str = "config";
    pub const VALIDATION: &str = "validation";
    pub const NOT_FOUND: &str = "not_found";
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const FORBIDDEN: &str = "forbidden";
    pub const CRYPTO: &str = "crypto";
    pub const INTERNAL: &str = "internal";
    pub const IO: &str = "io";
    pub const HTTP: &str = "http";

    pub const AUTH_MISSING_HEADER: &str = "auth.missing_header";
    pub const AUTH_BAD_FORMAT: &str = "auth.bad_format";
    pub const AUTH_TOKEN_INVALID: &str = "auth.token_invalid";
    pub const AUTH_NO_WORKSPACE: &str = "auth.no_workspace";
    pub const AUTH_USERNAME_INVALID: &str = "auth.username_invalid";
    pub const AUTH_USERNAME_TAKEN: &str = "auth.username_taken";
    pub const REFRESH_INVALID: &str = "auth.refresh_invalid";
    pub const OTP_TOO_MANY_ATTEMPTS: &str = "auth.otp_too_many_attempts";
    pub const OTP_INVALID: &str = "auth.otp_invalid";
    pub const EMAIL_SEND_FAILED: &str = "auth.email_send_failed";

    pub const SECRET_NOT_FOUND: &str = "secret.not_found";
    pub const SECRET_INVALID: &str = "secret.invalid";
    pub const AGENT_NOT_FOUND: &str = "agent.not_found";
    pub const RUN_NOT_FOUND: &str = "run.not_found";
    pub const CHANNEL_NOT_FOUND: &str = "channel.not_found";
    pub const PROVIDER_UNKNOWN: &str = "provider.unknown";
    pub const PROVIDER_CALL_FAILED: &str = "provider.call_failed";
}

#[derive(Error, Debug)]
pub enum AppError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("configuration error: {0}")]
    Config(#[from] config::ConfigError),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("internal error: {0}")]
    Internal(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    /// Business error with a stable machine-readable code (see [`codes`]).
    #[error("{detail}")]
    Coded {
        code: Cow<'static, str>,
        status: u16,
        detail: String,
    },
}

impl AppError {
    /// Builds a 422 from a `validator` error, with a clean English detail
    /// ("invalid email") — never the raw Rust debug of the validator.
    #[must_use]
    pub fn validation(err: &validator::ValidationErrors) -> Self {
        let field = match err.field_errors().keys().next() {
            Some(k) => k.to_string(),
            None => "request".to_string(),
        };
        AppError::coded(codes::VALIDATION, 422, format!("invalid {field}"))
    }

    /// Builds a coded business error from a compile-time code constant.
    pub fn coded(code: &'static str, status: u16, detail: impl Into<String>) -> Self {
        AppError::coded_owned(code, status, detail)
    }

    /// Builds a coded business error, owning the code (e.g. a code received over HTTP).
    pub fn coded_owned(
        code: impl Into<Cow<'static, str>>,
        status: u16,
        detail: impl Into<String>,
    ) -> Self {
        AppError::Coded {
            code: code.into(),
            status,
            detail: detail.into(),
        }
    }

    /// Stable machine-readable code, for clients to translate.
    #[must_use]
    pub fn code(&self) -> &str {
        match self {
            AppError::Database(_) => codes::DATABASE,
            AppError::Config(_) => codes::CONFIG,
            AppError::Validation(_) => codes::VALIDATION,
            AppError::NotFound(_) => codes::NOT_FOUND,
            AppError::Unauthorized(_) => codes::UNAUTHORIZED,
            AppError::Forbidden(_) => codes::FORBIDDEN,
            AppError::Crypto(_) => codes::CRYPTO,
            AppError::Internal(_) => codes::INTERNAL,
            AppError::Io(_) => codes::IO,
            AppError::Http(_) => codes::HTTP,
            AppError::Coded { code, .. } => code,
        }
    }

    #[must_use]
    pub fn status_code(&self) -> u16 {
        match self {
            AppError::Validation(_) => 422,
            AppError::NotFound(_) => 404,
            AppError::Unauthorized(_) => 401,
            AppError::Forbidden(_) => 403,
            AppError::Coded { status, .. } => *status,
            _ => 500,
        }
    }
}

impl AppError {
    /// Wire payload: `{"error": {"code": ..., "detail": ...}}`.
    #[must_use]
    pub fn error_json(&self) -> serde_json::Value {
        serde_json::json!({
            "error": {
                "code": self.code(),
                "detail": self.to_string(),
            }
        })
    }
}

impl axum::response::IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let status = axum::http::StatusCode::from_u16(self.status_code())
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        (status, axum::Json(self.error_json())).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::{codes, AppError};

    #[test]
    fn coded_error_exposes_code_status_and_detail() {
        let err = AppError::coded(codes::SECRET_NOT_FOUND, 404, "key abc not found");
        assert_eq!(err.code(), "secret.not_found");
        assert_eq!(err.status_code(), 404);
        assert_eq!(err.to_string(), "key abc not found");
    }

    #[test]
    fn wire_format_is_code_plus_detail() {
        let err = AppError::coded(codes::OTP_INVALID, 401, "invalid or expired code");
        let json = err.error_json();
        assert_eq!(json["error"]["code"], "auth.otp_invalid");
        assert_eq!(json["error"]["detail"], "invalid or expired code");
    }

    #[test]
    fn class_variants_have_class_codes() {
        assert_eq!(AppError::NotFound("x".into()).code(), codes::NOT_FOUND);
        assert_eq!(
            AppError::Unauthorized("x".into()).code(),
            codes::UNAUTHORIZED
        );
        assert_eq!(AppError::Validation("x".into()).status_code(), 422);
    }
}
