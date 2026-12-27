//! Encrypted secrets (provider keys): write with a provider picked from the catalog,
//! list (id + provider, never the value), delete by id. Workspace level. The upsert
//! conflict target matches the cascade-wide unique index (migration 1018); this
//! endpoint writes workspace-level rows only (all level columns NULL).

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    Json,
};
use uuid::Uuid;
use validator::Validate;

use shared::{
    crypto,
    error::{AppError, AppResult, ErrorCode},
    types::{CreateSecret, SecretMeta},
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

#[utoipa::path(post, path = "/api/v1/secrets", tag = "secrets", request_body = shared::types::CreateSecret, responses((status = 200, description = "Created secret", body = shared::types::SecretMeta), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn create_secret(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<CreateSecret>,
) -> AppResult<Json<SecretMeta>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;
    state.gateway.provider(&payload.provider)?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let ciphertext = crypto::encrypt(payload.value.as_bytes(), &state.master_key)?;

    let meta = sqlx::query_as!(
        SecretMeta,
        r#"INSERT INTO secrets (tenant_id, name, ciphertext, key_version, provider)
           VALUES ($1, $2, $3, $4, $5)
           ON CONFLICT (tenant_id, channel_id, agent_id, workflow_id, step_key, name)
           DO UPDATE SET ciphertext = EXCLUDED.ciphertext,
                         key_version = EXCLUDED.key_version,
                         provider = EXCLUDED.provider,
                         updated_at = now()
           RETURNING id, name, provider, key_version, updated_at"#,
        tenant_id,
        payload.name,
        ciphertext,
        crypto::KEY_VERSION,
        payload.provider
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(meta))
}

#[utoipa::path(delete, path = "/api/v1/secrets/{id}", tag = "secrets", params(("id" = uuid::Uuid, Path, description = "Secret id")), responses((status = 204, description = "Deleted"), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn delete_secret(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let result = sqlx::query!(
        r#"DELETE FROM secrets
           WHERE tenant_id = $1 AND id = $2"#,
        tenant_id,
        id
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    if result.rows_affected() == 0 {
        return Err(AppError::coded(
            ErrorCode::SecretNotFound,
            404,
            format!("key {id} not found"),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/v1/secrets", tag = "secrets", responses((status = 200, description = "Secret metadata (values never leave the server)", body = [shared::types::SecretMeta]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_secrets(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<SecretMeta>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let secrets = sqlx::query_as!(
        SecretMeta,
        r#"SELECT id, name, provider, key_version, updated_at FROM secrets
           WHERE tenant_id = $1 ORDER BY name"#,
        tenant_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(secrets))
}
