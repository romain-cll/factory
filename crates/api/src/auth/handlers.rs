use axum::{extract::State, Json};
use chrono::{Duration, Utc};
use serde::Serialize;
use uuid::Uuid;
use validator::Validate;

use shared::{
    error::{codes, AppError, AppResult},
    types::{
        RefreshRequest, RefreshResponse, RequestCode, RequestCodeResponse, VerifyCode,
        VerifyCodeResponse,
    },
};

use crate::auth::otp;
use crate::routes::AppState;

pub async fn request_code(
    State(state): State<AppState>,
    Json(payload): Json<RequestCode>,
) -> AppResult<Json<RequestCodeResponse>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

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

pub async fn verify_code(
    State(state): State<AppState>,
    Json(payload): Json<VerifyCode>,
) -> AppResult<Json<VerifyCodeResponse>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let code_row = check_code(
        &state.pool,
        &payload.email,
        &payload.code,
        &state.hash_pepper,
    )
    .await?;

    let account = upsert_account(&state.pool, &payload.email).await?;
    let workspace_id = ensure_workspace(&state.pool, account.id, &payload.email).await?;
    let device_id = create_device(&state.pool, account.id, &payload).await?;
    let refresh_token =
        create_session(&state.pool, account.id, device_id, &state.hash_pepper).await?;
    let access_token = make_jwt(&state.access_secret, account.id, &account.email)?;

    let _ = code_row;
    Ok(Json(VerifyCodeResponse {
        access_token,
        refresh_token,
        account_id: account.id,
        workspace_id,
    }))
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(payload): Json<RefreshRequest>,
) -> AppResult<Json<RefreshResponse>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let refresh_hash = otp::hash_code(&payload.refresh_token, &state.hash_pepper);
    let row = sqlx::query!(
        r#"SELECT s.account_id, s.expires_at, a.email
           FROM sessions s JOIN accounts a ON a.id = s.account_id
           WHERE s.refresh_hash = $1 AND s.revoked_at IS NULL"#,
        refresh_hash
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            codes::REFRESH_INVALID,
            401,
            "invalid or revoked refresh token",
        )
    })?;

    if row.expires_at <= Utc::now() {
        return Err(AppError::coded(
            codes::REFRESH_INVALID,
            401,
            "session expired, please sign in again",
        ));
    }

    let access_token = make_jwt(&state.access_secret, row.account_id, &row.email)?;
    Ok(Json(RefreshResponse { access_token }))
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
            codes::OTP_INVALID,
            401,
            "invalid or expired code",
        ));
    };
    if row.attempts >= otp::MAX_ATTEMPTS {
        return Err(AppError::coded(
            codes::OTP_TOO_MANY_ATTEMPTS,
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
            codes::OTP_INVALID,
            401,
            "invalid or expired code",
        ));
    }
    sqlx::query!(
        r#"UPDATE auth_codes SET consumed_at = now() WHERE id = $1"#,
        row.id
    )
    .execute(pool)
    .await
    .map_err(AppError::Database)?;
    Ok(row)
}

struct AccountRow {
    id: Uuid,
    email: String,
}

async fn upsert_account(pool: &sqlx::PgPool, email: &str) -> AppResult<AccountRow> {
    sqlx::query_as!(
        AccountRow,
        r#"INSERT INTO accounts (email, name) VALUES ($1, $2)
           ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email
           RETURNING id, email"#,
        email,
        email
    )
    .fetch_one(pool)
    .await
    .map_err(AppError::Database)
}

async fn ensure_workspace(pool: &sqlx::PgPool, account_id: Uuid, email: &str) -> AppResult<Uuid> {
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
    let ws = sqlx::query_scalar!(
        r#"INSERT INTO workspaces (name) VALUES ($1) RETURNING id"#,
        format!("{email}'s workspace")
    )
    .fetch_one(pool)
    .await
    .map_err(AppError::Database)?;
    sqlx::query!(
        r#"INSERT INTO workspace_members (tenant_id, account_id, role) VALUES ($1, $2, 'owner')
           ON CONFLICT (tenant_id, account_id) DO NOTHING"#,
        ws,
        account_id
    )
    .execute(pool)
    .await
    .map_err(AppError::Database)?;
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

async fn create_session(
    pool: &sqlx::PgPool,
    account_id: Uuid,
    device_id: Uuid,
    pepper: &str,
) -> AppResult<String> {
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
    .execute(pool)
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
