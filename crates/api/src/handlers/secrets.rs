//! Encrypted secrets (provider keys): write with a provider picked from the catalog,
//! list (id + provider, never the value), delete by id. Workspace level.

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    Json,
};
use uuid::Uuid;
use validator::Validate;

use shared::{
    crypto,
    error::{codes, AppError, AppResult},
    types::{CreateSecret, SecretMeta},
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

pub async fn create_secret(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<CreateSecret>,
) -> AppResult<Json<SecretMeta>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;
    state.gateway.provider(&payload.provider)?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let ciphertext = crypto::encrypt(payload.value.as_bytes(), &state.master_key)?;

    let meta = sqlx::query_as!(
        SecretMeta,
        r#"INSERT INTO secrets (tenant_id, name, ciphertext, key_version, provider)
           VALUES ($1, $2, $3, $4, $5)
           ON CONFLICT (tenant_id, group_id, agent_id, workflow_id, step_key, name)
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

pub async fn delete_secret(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let result = sqlx::query!(
        r#"DELETE FROM secrets
           WHERE tenant_id = $1 AND id = $2
             AND group_id IS NULL AND agent_id IS NULL
             AND workflow_id IS NULL AND step_key IS NULL"#,
        tenant_id,
        id
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    if result.rows_affected() == 0 {
        return Err(AppError::coded(
            codes::SECRET_NOT_FOUND,
            404,
            format!("key {id} not found"),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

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
