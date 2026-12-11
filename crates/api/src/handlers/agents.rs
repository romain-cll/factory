use axum::{
    extract::{Extension, Path, State},
    Json,
};
use uuid::Uuid;
use validator::Validate;

use shared::{
    error::{AppError, AppResult, ErrorCode},
    types::{Agent, CreateAgent},
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

#[utoipa::path(get, path = "/api/v1/agents", tag = "agents", responses((status = 200, description = "Agents of the workspace", body = [shared::types::Agent]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_agents(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<Agent>>> {
    let account_id = auth.0;
    let tenant_id = resolve_tenant(&state.pool, account_id).await?;

    let agents = sqlx::query_as!(
        Agent,
        r#"SELECT id, tenant_id, name, mission, model, fallback_model, status, created_at
           FROM agents WHERE tenant_id = $1 ORDER BY created_at DESC"#,
        tenant_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(agents))
}

#[utoipa::path(get, path = "/api/v1/agents/{id}", tag = "agents", params(("id" = uuid::Uuid, Path, description = "Agent id")), responses((status = 200, description = "Agent", body = shared::types::Agent), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn get_agent(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Agent>> {
    let account_id = auth.0;
    let tenant_id = resolve_tenant(&state.pool, account_id).await?;

    let agent = sqlx::query_as!(
        Agent,
        r#"SELECT id, tenant_id, name, mission, model, fallback_model, status, created_at
           FROM agents WHERE id = $1 AND tenant_id = $2"#,
        id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::AgentNotFound,
            404,
            format!("agent {id} not found"),
        )
    })?;
    Ok(Json(agent))
}

#[utoipa::path(post, path = "/api/v1/agents", tag = "agents", request_body = shared::types::CreateAgent, responses((status = 200, description = "Created agent", body = shared::types::Agent), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn create_agent(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<CreateAgent>,
) -> AppResult<Json<Agent>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let account_id = auth.0;
    let tenant_id = resolve_tenant(&state.pool, account_id).await?;

    let agent = sqlx::query_as!(
        Agent,
        r#"INSERT INTO agents (tenant_id, name, mission, model, fallback_model, status)
           VALUES ($1, $2, $3, $4, $5, 'active')
           RETURNING id, tenant_id, name, mission, model, fallback_model, status, created_at"#,
        tenant_id,
        payload.name,
        payload.mission,
        payload.model,
        payload.fallback_model
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(agent))
}
