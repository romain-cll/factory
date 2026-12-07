use axum::{
    extract::{Extension, Path, State},
    Json,
};
use uuid::Uuid;
use validator::Validate;

use shared::{
    error::{codes, AppError, AppResult},
    types::{CreateGroup, Group},
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

pub async fn list_groups(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<Group>>> {
    let account_id = auth.0;
    let tenant_id = resolve_tenant(&state.pool, account_id).await?;

    let groups = sqlx::query_as!(
        Group,
        r#"SELECT id, tenant_id, name, visibility, created_at
           FROM groups WHERE tenant_id = $1 ORDER BY created_at DESC"#,
        tenant_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(groups))
}

pub async fn get_group(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Group>> {
    let account_id = auth.0;
    let tenant_id = resolve_tenant(&state.pool, account_id).await?;

    let group = sqlx::query_as!(
        Group,
        r#"SELECT id, tenant_id, name, visibility, created_at
           FROM groups WHERE id = $1 AND tenant_id = $2"#,
        id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::coded(codes::GROUP_NOT_FOUND, 404, format!("group {id} not found")))?;
    Ok(Json(group))
}

pub async fn create_group(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<CreateGroup>,
) -> AppResult<Json<Group>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;
    if !matches!(payload.visibility.as_str(), "shared" | "isolated") {
        return Err(AppError::Validation(
            "visibility must be shared or isolated".to_string(),
        ));
    }

    let account_id = auth.0;
    let tenant_id = resolve_tenant(&state.pool, account_id).await?;

    let group = sqlx::query_as!(
        Group,
        r#"INSERT INTO groups (tenant_id, name, visibility)
           VALUES ($1, $2, $3)
           RETURNING id, tenant_id, name, visibility, created_at"#,
        tenant_id,
        payload.name,
        payload.visibility
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(group))
}
