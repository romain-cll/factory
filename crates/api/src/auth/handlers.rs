use axum::{
    extract::{Extension, Query, State},
    Json,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use shared::{
    error::{AppError, AppResult, ErrorCode},
    types::{
        AccountProfile, RefreshRequest, RefreshResponse, RequestCode, RequestCodeResponse,
        UsernameAvailability, VerifyCode, VerifyCodeResponse,
    },
};

use crate::auth::otp;
use crate::middleware::auth::AuthAccount;
use crate::routes::AppState;

#[utoipa::path(post, path = "/api/v1/auth/request-code", tag = "auth", request_body = shared::types::RequestCode, responses((status = 200, description = "OTP code sent", body = shared::types::RequestCodeResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn request_code(
    State(state): State<AppState>,
    Json(payload): Json<RequestCode>,
) -> AppResult<Json<RequestCodeResponse>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let code = otp::generate_code();
    let code_hash = otp::hash_code(&code, &state.hash_pepper);
    let expires_at = Utc::now() + Duration::seconds(otp::CODE_TTL_SECS);

    sqlx::query!(
        r#"INSERT INTO auth_codes (email, code_hash, purpose, expires_at)
           VALUES ($1, $2, 'login', $3)"#,
        payload.email,
        code_hash,
        expires_at
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    state.email_sender.send_otp(&payload.email, &code).await?;

    Ok(Json(RequestCodeResponse { ok: true }))
}

#[utoipa::path(post, path = "/api/v1/auth/verify-code", tag = "auth", request_body = shared::types::VerifyCode, responses((status = 200, description = "Session tokens or signup required", body = shared::types::VerifyCodeResponse), (status = 401, description = "Invalid code", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn verify_code(
    State(state): State<AppState>,
    Json(payload): Json<VerifyCode>,
) -> AppResult<Json<VerifyCodeResponse>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let code_row = check_code(
        &state.pool,
        &payload.email,
        &payload.code,
        &state.hash_pepper,
    )
    .await?;

    let existing = find_account(&state.pool, &payload.email).await?;
    let account = match existing {
        Some(account) => account,
        None => match payload.unique_username.as_deref() {
            None => return Ok(Json(VerifyCodeResponse::SignupRequired)),
            Some(unique_username) => {
                create_account(&state.pool, &payload.email, unique_username).await?
            }
        },
    };
    consume_code(&state.pool, code_row.id).await?;

    let workspace_id = ensure_workspace(&state.pool, account.id, &account.unique_username).await?;
    let device_id = create_device(&state.pool, account.id, &payload).await?;
    let refresh_token =
        create_session(&state.pool, account.id, Some(device_id), &state.hash_pepper).await?;
    let access_token = make_jwt(&state.access_secret, account.id, &account.email)?;

    Ok(Json(VerifyCodeResponse::Authenticated {
        access_token,
        refresh_token,
        account_id: account.id,
        workspace_id,
    }))
}

#[utoipa::path(get, path = "/api/v1/auth/me", tag = "auth", responses((status = 200, description = "Account of the current session", body = shared::types::AccountProfile), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn me(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<AccountProfile>> {
    let account = sqlx::query_as!(
        AccountProfile,
        r#"SELECT id, email, name, unique_username FROM accounts WHERE id = $1"#,
        auth.0
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::coded(ErrorCode::Unauthorized, 401, "account not found"))?;
    Ok(Json(account))
}

#[derive(Deserialize)]
pub struct UsernameAvailableQuery {
    username: String,
}

#[utoipa::path(get, path = "/api/v1/auth/username-available", tag = "auth", params(("username" = String, Query, description = "Username to check")), responses((status = 200, description = "Availability", body = shared::types::UsernameAvailability)))]
pub async fn username_available(
    State(state): State<AppState>,
    Query(query): Query<UsernameAvailableQuery>,
) -> AppResult<Json<UsernameAvailability>> {
    let lowercase = query.username.to_ascii_lowercase();
    let valid = validate_unique_username(&lowercase).is_ok();
    let available = if valid {
        let taken = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM accounts WHERE unique_username = $1)"#,
            lowercase
        )
        .fetch_one(&state.pool)
        .await
        .map_err(AppError::Database)?
        .unwrap_or(true);
        !taken
    } else {
        false
    };
    Ok(Json(UsernameAvailability { valid, available }))
}

#[utoipa::path(post, path = "/api/v1/auth/refresh", tag = "auth", request_body = shared::types::RefreshRequest, responses((status = 200, description = "New token pair, the presented refresh token is revoked", body = shared::types::RefreshResponse), (status = 401, description = "Invalid refresh token", body = shared::error::ErrorResponse)))]
pub async fn refresh(
    State(state): State<AppState>,
    Json(payload): Json<RefreshRequest>,
) -> AppResult<Json<RefreshResponse>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let refresh_hash = otp::hash_code(&payload.refresh_token, &state.hash_pepper);
    let row = sqlx::query!(
        r#"SELECT s.id, s.device_id, s.account_id, s.expires_at, a.email
           FROM sessions s JOIN accounts a ON a.id = s.account_id
           WHERE s.refresh_hash = $1 AND s.revoked_at IS NULL"#,
        refresh_hash
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::RefreshInvalid,
            401,
            "invalid or revoked refresh token",
        )
    })?;

    if row.expires_at <= Utc::now() {
        return Err(AppError::coded(
            ErrorCode::RefreshInvalid,
            401,
            "session expired, please sign in again",
        ));
    }

    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    sqlx::query!(
        r#"UPDATE sessions SET revoked_at = now() WHERE id = $1"#,
        row.id
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    let refresh_token =
        create_session(&mut *tx, row.account_id, row.device_id, &state.hash_pepper).await?;
    tx.commit().await.map_err(AppError::Database)?;

    let access_token = make_jwt(&state.access_secret, row.account_id, &row.email)?;
    Ok(Json(RefreshResponse {
        access_token,
        refresh_token,
    }))
}

struct CodeRow {
    id: Uuid,
    code_hash: String,
    attempts: i32,
}

async fn check_code(
    pool: &sqlx::PgPool,
    email: &str,
    code: &str,
    pepper: &str,
) -> AppResult<CodeRow> {
    let row = sqlx::query_as!(
        CodeRow,
        r#"SELECT id, code_hash, attempts FROM auth_codes
           WHERE email = $1 AND purpose = 'login' AND consumed_at IS NULL
           ORDER BY created_at DESC LIMIT 1"#,
        email
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)?;

    let Some(row) = row else {
        return Err(AppError::coded(
            ErrorCode::OtpInvalid,
            401,
            "invalid or expired code",
        ));
    };
    if row.attempts >= otp::MAX_ATTEMPTS {
        return Err(AppError::coded(
            ErrorCode::OtpTooManyAttempts,
            401,
            "too many attempts",
        ));
    }
    sqlx::query!(
        r#"UPDATE auth_codes SET attempts = attempts + 1 WHERE id = $1"#,
        row.id
    )
    .execute(pool)
    .await
    .map_err(AppError::Database)?;
    if !otp::verify_code(code, &row.code_hash, pepper) {
        return Err(AppError::coded(
            ErrorCode::OtpInvalid,
            401,
            "invalid or expired code",
        ));
    }
    Ok(row)
}

/// Marks the code as used, only once the account actually exists (login or signup
/// completed), so the signup step can re-verify the same code with a username.
async fn consume_code(pool: &sqlx::PgPool, code_id: Uuid) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE auth_codes SET consumed_at = now() WHERE id = $1"#,
        code_id
    )
    .execute(pool)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

struct AccountRow {
    id: Uuid,
    email: String,
    unique_username: String,
}

fn validate_unique_username(unique_username: &str) -> AppResult<()> {
    let valid = unique_username.len() >= 3
        && unique_username.len() <= 30
        && unique_username
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if valid {
        Ok(())
    } else {
        Err(AppError::coded(
            ErrorCode::AuthUsernameInvalid,
            422,
            "unique_username must be 3-30 chars, lowercase letters, digits, _ or -",
        ))
    }
}

async fn find_account(pool: &sqlx::PgPool, email: &str) -> AppResult<Option<AccountRow>> {
    sqlx::query_as!(
        AccountRow,
        r#"SELECT id, email, unique_username FROM accounts WHERE email = $1"#,
        email
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)
}

async fn create_account(
    pool: &sqlx::PgPool,
    email: &str,
    unique_username: &str,
) -> AppResult<AccountRow> {
    let lowercase = unique_username.to_ascii_lowercase();
    validate_unique_username(&lowercase)?;
    sqlx::query_as!(
        AccountRow,
        r#"INSERT INTO accounts (email, name, unique_username) VALUES ($1, $2, $3)
           RETURNING id, email, unique_username"#,
        email,
        lowercase.as_str(),
        lowercase
    )
    .fetch_one(pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => AppError::coded(
            ErrorCode::AuthUsernameTaken,
            409,
            format!("unique_username {lowercase} is already taken"),
        ),
        other => AppError::Database(other),
    })
}

/// First-run seed: a "General" category with a #general channel, so the app is
/// never empty after signup. Runs in the workspace-creation transaction.
async fn seed_default_channels(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: Uuid,
) -> AppResult<()> {
    let category = sqlx::query_scalar!(
        r#"INSERT INTO channels (tenant_id, kind, name) VALUES ($1, 'category', 'General') RETURNING id"#,
        tenant_id
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    let channel = sqlx::query_scalar!(
        r#"INSERT INTO channels (tenant_id, kind, parent_id, name) VALUES ($1, 'channel', $2, 'general') RETURNING id"#,
        tenant_id,
        category
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    let _ = channel;
    Ok(())
}

async fn ensure_workspace(
    pool: &sqlx::PgPool,
    account_id: Uuid,
    unique_username: &str,
) -> AppResult<Uuid> {
    let existing = sqlx::query_scalar!(
        r#"SELECT tenant_id FROM workspace_members WHERE account_id = $1 AND archived_at IS NULL LIMIT 1"#,
        account_id
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)?;
    if let Some(t) = existing {
        return Ok(t);
    }
    let mut tx = pool.begin().await.map_err(AppError::Database)?;
    let ws = sqlx::query_scalar!(
        r#"INSERT INTO workspaces (name) VALUES ($1) RETURNING id"#,
        format!("{unique_username}'s workspace")
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    seed_default_channels(&mut tx, ws).await?;
    crate::handlers::settings::seed_workspace_defaults(&mut tx, ws).await?;
    sqlx::query!(
        r#"INSERT INTO workspace_members (tenant_id, account_id, role) VALUES ($1, $2, 'owner')
           ON CONFLICT (tenant_id, account_id) DO NOTHING"#,
        ws,
        account_id
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;
    Ok(ws)
}

async fn create_device(
    pool: &sqlx::PgPool,
    account_id: Uuid,
    payload: &VerifyCode,
) -> AppResult<Uuid> {
    let device = sqlx::query_scalar!(
        r#"INSERT INTO devices (account_id, platform, push_token, public_key)
           VALUES ($1, $2, $3, $4) RETURNING id"#,
        account_id,
        payload.platform,
        payload.push_token,
        payload.public_key
    )
    .fetch_one(pool)
    .await
    .map_err(AppError::Database)?;
    Ok(device)
}

async fn create_session<'e, E>(
    executor: E,
    account_id: Uuid,
    device_id: Option<Uuid>,
    pepper: &str,
) -> AppResult<String>
where
    E: sqlx::PgExecutor<'e>,
{
    let refresh_token = Uuid::new_v4().to_string();
    let refresh_hash = otp::hash_code(&refresh_token, pepper);
    let expires_at = Utc::now() + Duration::days(30);
    sqlx::query!(
        r#"INSERT INTO sessions (account_id, device_id, refresh_hash, expires_at)
           VALUES ($1, $2, $3, $4)"#,
        account_id,
        device_id,
        refresh_hash,
        expires_at
    )
    .execute(executor)
    .await
    .map_err(AppError::Database)?;
    Ok(refresh_token)
}

fn make_jwt(secret: &str, account_id: Uuid, email: &str) -> AppResult<String> {
    use jsonwebtoken::{encode, EncodingKey, Header};
    #[derive(Serialize)]
    struct Claims {
        sub: String,
        email: String,
        exp: i64,
    }
    let claims = Claims {
        sub: account_id.to_string(),
        email: email.to_string(),
        exp: (Utc::now() + Duration::minutes(15)).timestamp(),
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("jwt: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{decode, DecodingKey, Validation};
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct TestClaims {
        sub: String,
        exp: i64,
    }

    #[test]
    fn jwt_porte_le_compte_et_expire_dans_15_minutes() {
        let account_id = Uuid::new_v4();
        let token = make_jwt("secret-test", account_id, "t@est.dev").unwrap();
        let data = decode::<TestClaims>(
            &token,
            &DecodingKey::from_secret(b"secret-test"),
            &Validation::default(),
        )
        .unwrap();
        assert_eq!(data.claims.sub, account_id.to_string());
        let ttl = data.claims.exp - Utc::now().timestamp();
        assert!((890..=901).contains(&ttl), "unexpected ttl: {ttl}");
    }

    #[test]
    fn jwt_rejette_avec_un_autre_secret() {
        let token = make_jwt("secret-a", Uuid::new_v4(), "t@est.dev").unwrap();
        assert!(decode::<TestClaims>(
            &token,
            &DecodingKey::from_secret(b"secret-b"),
            &Validation::default(),
        )
        .is_err());
    }
}
