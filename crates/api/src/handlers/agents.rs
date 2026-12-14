//! Agents of the workspace: Discord-style bots created outside categories, run
//! on demand or woken by a mention. Archiving is a soft delete
//! (`archived_at`): the agent leaves the list and stops being usable, while its
//! messages, runs and channel memberships are kept.

use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use shared::{
    error::{AppError, AppResult, ErrorCode},
    search::escape_like,
    types::{Agent, CreateAgent, UpdateAgent},
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

const AGENT_LIMIT: i64 = 50;

#[derive(Debug, Default, Deserialize)]
pub struct ListAgentsParams {
    q: Option<String>,
    limit: Option<i64>,
}

#[utoipa::path(get, path = "/api/v1/agents", tag = "agents", params(("q" = Option<String>, Query, description = "Name filter, matched anywhere, case-insensitively"), ("limit" = Option<i64>, Query, description = "Rows to return, 50 at most")), responses((status = 200, description = "Agents of the workspace", body = [shared::types::Agent]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_agents(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Query(params): Query<ListAgentsParams>,
) -> AppResult<Json<Vec<Agent>>> {
    let account_id = auth.0;
    let tenant_id = resolve_tenant(&state.pool, account_id).await?;
    let query = params
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(escape_like);
    let limit = params.limit.unwrap_or(AGENT_LIMIT).clamp(1, AGENT_LIMIT);

    let agents = sqlx::query_as!(
        Agent,
        r#"SELECT id, tenant_id, name, mission, model, fallback_model, status, created_at
           FROM agents
           WHERE tenant_id = $1
             AND archived_at IS NULL
             AND ($2::text IS NULL OR name ILIKE '%' || $2 || '%')
           ORDER BY created_at DESC
           LIMIT $3"#,
        tenant_id,
        query,
        limit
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
           FROM agents WHERE id = $1 AND tenant_id = $2 AND archived_at IS NULL"#,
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

#[utoipa::path(patch, path = "/api/v1/agents/{id}", tag = "agents", params(("id" = uuid::Uuid, Path, description = "Agent id")), request_body = shared::types::UpdateAgent, responses((status = 200, description = "Updated agent", body = shared::types::Agent), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn update_agent(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(agent_id): Path<Uuid>,
    Json(payload): Json<UpdateAgent>,
) -> AppResult<Json<Agent>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let model = payload.model.as_deref().filter(|value| !value.is_empty());
    let fallback_model = payload
        .fallback_model
        .as_deref()
        .filter(|value| !value.is_empty());

    let agent = sqlx::query_as!(
        Agent,
        r#"UPDATE agents
           SET name = $3, mission = $4, model = $5, fallback_model = $6
           WHERE tenant_id = $1 AND id = $2 AND archived_at IS NULL
           RETURNING id, tenant_id, name, mission, model, fallback_model, status, created_at"#,
        tenant_id,
        agent_id,
        payload.name.trim(),
        payload.mission,
        model,
        fallback_model
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?;

    agent.map(Json).ok_or_else(|| {
        AppError::coded(
            ErrorCode::AgentNotFound,
            404,
            format!("agent {agent_id} not found"),
        )
    })
}

#[utoipa::path(delete, path = "/api/v1/agents/{id}", tag = "agents", params(("id" = uuid::Uuid, Path, description = "Agent id")), responses((status = 204, description = "Archived"), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn archive_agent(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(agent_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let result = sqlx::query!(
        r#"UPDATE agents SET archived_at = now()
           WHERE tenant_id = $1 AND id = $2 AND archived_at IS NULL"#,
        tenant_id,
        agent_id
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    if result.rows_affected() == 0 {
        return Err(AppError::coded(
            ErrorCode::AgentNotFound,
            404,
            format!("agent {agent_id} not found"),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}
