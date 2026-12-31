//! Typed application errors. Never `unwrap` outside tests.
//!
//! Wire format: `{"error": {"code": "...", "detail": "..."}}`. `code` is a stable,
//! machine-readable identifier (see [`ErrorCode`]) that clients translate; `detail` is a
//! human-readable English message for logs/tests/fallback and must never contain a
//! secret value.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use utoipa::ToSchema;

/// Stable machine-readable error codes, shared by API (emits) and desktop (translates).
/// The serde rename is the exact wire value, exported to TS/OpenAPI via the derives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub enum ErrorCode {
    #[serde(rename = "database")]
    Database,
    #[serde(rename = "config")]
    Config,
    #[serde(rename = "validation")]
    Validation,
    #[serde(rename = "not_found")]
    NotFound,
    #[serde(rename = "unauthorized")]
    Unauthorized,
    #[serde(rename = "forbidden")]
    Forbidden,
    #[serde(rename = "crypto")]
    Crypto,
    #[serde(rename = "internal")]
    Internal,
    #[serde(rename = "io")]
    Io,
    #[serde(rename = "http")]
    Http,
    #[serde(rename = "auth.missing_header")]
    AuthMissingHeader,
    #[serde(rename = "auth.bad_format")]
    AuthBadFormat,
    #[serde(rename = "auth.token_invalid")]
    AuthTokenInvalid,
    #[serde(rename = "auth.no_workspace")]
    AuthNoWorkspace,
    #[serde(rename = "auth.username_invalid")]
    AuthUsernameInvalid,
    #[serde(rename = "auth.username_taken")]
    AuthUsernameTaken,
    #[serde(rename = "auth.refresh_invalid")]
    RefreshInvalid,
    #[serde(rename = "auth.otp_too_many_attempts")]
    OtpTooManyAttempts,
    #[serde(rename = "auth.otp_invalid")]
    OtpInvalid,
    #[serde(rename = "auth.email_send_failed")]
    EmailSendFailed,
    #[serde(rename = "secret.not_found")]
    SecretNotFound,
    #[serde(rename = "secret.invalid")]
    SecretInvalid,
    #[serde(rename = "agent.not_found")]
    AgentNotFound,
    #[serde(rename = "session.not_found")]
    SessionNotFound,
    #[serde(rename = "session.input_not_found")]
    SessionInputNotFound,
    #[serde(rename = "session.not_waiting")]
    SessionNotWaiting,
    #[serde(rename = "session.interrupted")]
    Interrupted,
    #[serde(rename = "session.missing_destination")]
    MissingDestination,
    #[serde(rename = "session.too_many_steps")]
    TooManySteps,
    #[serde(rename = "session.replay_exhausted")]
    ReplayExhausted,
    #[serde(rename = "channel.not_found")]
    ChannelNotFound,
    #[serde(rename = "model.unset")]
    ModelUnset,
    #[serde(rename = "provider.unknown")]
    ProviderUnknown,
    #[serde(rename = "provider.call_failed")]
    ProviderCallFailed,
    #[serde(rename = "setting.unknown_key")]
    SettingUnknownKey,
    #[serde(rename = "setting.invalid_value")]
    SettingInvalidValue,
    #[serde(rename = "setting.invalid_level")]
    SettingInvalidLevel,
    #[serde(rename = "setting.target_not_found")]
    SettingTargetNotFound,
    #[serde(rename = "setting.not_found")]
    SettingNotFound,
}

impl ErrorCode {
    /// The exact wire value of the code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Database => "database",
            Self::Config => "config",
            Self::Validation => "validation",
            Self::NotFound => "not_found",
            Self::Unauthorized => "unauthorized",
            Self::Forbidden => "forbidden",
            Self::Crypto => "crypto",
            Self::Internal => "internal",
            Self::Io => "io",
            Self::Http => "http",
            Self::AuthMissingHeader => "auth.missing_header",
            Self::AuthBadFormat => "auth.bad_format",
            Self::AuthTokenInvalid => "auth.token_invalid",
            Self::AuthNoWorkspace => "auth.no_workspace",
            Self::AuthUsernameInvalid => "auth.username_invalid",
            Self::AuthUsernameTaken => "auth.username_taken",
            Self::RefreshInvalid => "auth.refresh_invalid",
            Self::OtpTooManyAttempts => "auth.otp_too_many_attempts",
            Self::OtpInvalid => "auth.otp_invalid",
            Self::EmailSendFailed => "auth.email_send_failed",
            Self::SecretNotFound => "secret.not_found",
            Self::SecretInvalid => "secret.invalid",
            Self::AgentNotFound => "agent.not_found",
            Self::SessionNotFound => "session.not_found",
            Self::SessionInputNotFound => "session.input_not_found",
            Self::SessionNotWaiting => "session.not_waiting",
            Self::Interrupted => "session.interrupted",
            Self::MissingDestination => "session.missing_destination",
            Self::TooManySteps => "session.too_many_steps",
            Self::ReplayExhausted => "session.replay_exhausted",
            Self::ChannelNotFound => "channel.not_found",
            Self::ModelUnset => "model.unset",
            Self::ProviderUnknown => "provider.unknown",
            Self::ProviderCallFailed => "provider.call_failed",
            Self::SettingUnknownKey => "setting.unknown_key",
            Self::SettingInvalidValue => "setting.invalid_value",
            Self::SettingInvalidLevel => "setting.invalid_level",
            Self::SettingTargetNotFound => "setting.target_not_found",
            Self::SettingNotFound => "setting.not_found",
        }
    }
}

/// Wire payload of an error: `{"error": {"code": ..., "detail": ...}}`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ErrorResponse {
    pub error: ErrorBody,
}

/// Inner error body: stable `code` + English `detail` (logs/tests only, never secrets).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ErrorBody {
    pub code: ErrorCode,
    pub detail: String,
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

    /// Business error with a stable machine-readable code (see [`ErrorCode`]).
    #[error("{detail}")]
    Coded {
        code: ErrorCode,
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
        AppError::coded(ErrorCode::Validation, 422, format!("invalid {field}"))
    }

    /// Builds a coded business error from a compile-time [`ErrorCode`].
    pub fn coded(code: ErrorCode, status: u16, detail: impl Into<String>) -> Self {
        AppError::Coded {
            code,
            status,
            detail: detail.into(),
        }
    }

    /// Stable machine-readable code, for clients to translate.
    #[must_use]
    pub fn code(&self) -> &str {
        match self {
            AppError::Database(_) => ErrorCode::Database.as_str(),
            AppError::Config(_) => ErrorCode::Config.as_str(),
            AppError::Validation(_) => ErrorCode::Validation.as_str(),
            AppError::NotFound(_) => ErrorCode::NotFound.as_str(),
            AppError::Unauthorized(_) => ErrorCode::Unauthorized.as_str(),
            AppError::Forbidden(_) => ErrorCode::Forbidden.as_str(),
            AppError::Crypto(_) => ErrorCode::Crypto.as_str(),
            AppError::Internal(_) => ErrorCode::Internal.as_str(),
            AppError::Io(_) => ErrorCode::Io.as_str(),
            AppError::Http(_) => ErrorCode::Http.as_str(),
            AppError::Coded { code, .. } => code.as_str(),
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
    use super::{AppError, ErrorCode};

    #[test]
    fn coded_error_exposes_code_status_and_detail() {
        let err = AppError::coded(ErrorCode::SecretNotFound, 404, "key abc not found");
        assert_eq!(err.code(), "secret.not_found");
        assert_eq!(err.status_code(), 404);
        assert_eq!(err.to_string(), "key abc not found");
    }

    #[test]
    fn wire_format_is_code_plus_detail() {
        let err = AppError::coded(ErrorCode::OtpInvalid, 401, "invalid or expired code");
        let json = err.error_json();
        assert_eq!(json["error"]["code"], "auth.otp_invalid");
        assert_eq!(json["error"]["detail"], "invalid or expired code");
    }

    #[test]
    fn class_variants_have_class_codes() {
        assert_eq!(
            AppError::NotFound("x".into()).code(),
            ErrorCode::NotFound.as_str()
        );
        assert_eq!(
            AppError::Unauthorized("x".into()).code(),
            ErrorCode::Unauthorized.as_str()
        );
        assert_eq!(AppError::Validation("x".into()).status_code(), 422);
    }
}
