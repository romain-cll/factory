//! Authentication: verifies the JWT (`HS256`) and sets `account_id` in the extensions.
//! The workspace (tenant) is resolved from `workspace_members` on the handler side.

use axum::{
    extract::{Request, State},
    http::header::AUTHORIZATION,
    middleware::Next,
    response::Response,
};
use serde::Deserialize;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};

use crate::routes::AppState;

#[derive(Debug, Clone, Copy)]
pub struct AuthAccount(pub Uuid);

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
}

/// Verifies a raw JWT and returns the account id. Shared by the HTTP middleware
/// (Authorization header) and the WebSocket handler (query param).
pub fn authenticate_token(access_secret: &str, token: &str) -> AppResult<Uuid> {
    let mut validation = jsonwebtoken::Validation::default();
    validation.validate_exp = true;
    let data = jsonwebtoken::decode::<Claims>(
        token,
        &jsonwebtoken::DecodingKey::from_secret(access_secret.as_bytes()),
        &validation,
    )
    .map_err(|_| AppError::coded(ErrorCode::AuthTokenInvalid, 401, "invalid or expired token"))?;

    Uuid::parse_str(&data.claims.sub)
        .map_err(|_| AppError::coded(ErrorCode::AuthTokenInvalid, 401, "invalid sub"))
}

pub async fn require_auth(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .ok_or_else(|| {
            AppError::coded(
                ErrorCode::AuthMissingHeader,
                401,
                "missing Authorization header",
            )
        })?;

    let token = header
        .strip_prefix("Bearer ")
        .ok_or_else(|| AppError::coded(ErrorCode::AuthBadFormat, 401, "expected Bearer format"))?;

    let account_id = authenticate_token(&state.access_secret, token)?;

    req.extensions_mut().insert(AuthAccount(account_id));
    Ok(next.run(req).await)
}

pub async fn resolve_tenant(pool: &sqlx::PgPool, account_id: Uuid) -> AppResult<Uuid> {
    sqlx::query_scalar!(
        r#"SELECT tenant_id FROM workspace_members WHERE account_id = $1 AND archived_at IS NULL LIMIT 1"#,
        account_id
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::coded(ErrorCode::AuthNoWorkspace, 403, "no workspace for this account"))
}
