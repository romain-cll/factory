//! Global event log: one row per business fact (model call, run, message,
//! secret). Read-only here, rows are written by the handler that produces the
//! fact. `data` never carries a prompt, a response or a secret.

use axum::{
    extract::{Extension, Query, State},
    Json,
};
use serde::Deserialize;

use shared::{
    error::{AppError, AppResult},
    types::Event,
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

const EVENT_LIMIT: i64 = 100;
const EVENT_MAX_LIMIT: i64 = 500;

#[derive(Debug, Default, Deserialize)]
pub struct ListEventsParams {
    category: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[utoipa::path(get, path = "/api/v1/events", tag = "events", params(("category" = Option<String>, Query, description = "Only this category (`model`, `run`, `message`, …)"), ("limit" = Option<i64>, Query, description = "Rows to return, 500 at most"), ("offset" = Option<i64>, Query, description = "Rows to skip, newest first")), responses((status = 200, description = "Events of the workspace, newest first", body = [shared::types::Event]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_events(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Query(params): Query<ListEventsParams>,
) -> AppResult<Json<Vec<Event>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let category = params
        .category
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let limit = params
        .limit
        .unwrap_or(EVENT_LIMIT)
        .clamp(1, EVENT_MAX_LIMIT);
    let offset = params.offset.unwrap_or(0).max(0);

    let events = sqlx::query_as!(
        Event,
        r#"SELECT id, tenant_id, channel_id, trace_id, session_id, actor_account_id, actor_agent_id,
                  category, type AS event_type, data, created_at
           FROM events
           WHERE tenant_id = $1
             AND ($2::text IS NULL OR category = $2)
           ORDER BY created_at DESC
           LIMIT $3 OFFSET $4"#,
        tenant_id,
        category,
        limit,
        offset
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;

    Ok(Json(events))
}
