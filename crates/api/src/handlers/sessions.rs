//! Sessions: the provider conversation of one agent in one thread. Read one, list
//! those of a thread, write a note in one (which wakes it like a mention), stop
//! one.

use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use shared::error::{AppError, AppResult};
use shared::types::{CreateSessionInput, Session};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;
use crate::sessions;

/// Sessions of one thread: one per agent that answered there.
#[derive(Debug, Deserialize)]
pub struct ThreadSessions {
    pub thread_root_id: Uuid,
}

#[utoipa::path(get, path = "/api/v1/sessions", tag = "sessions", params(("thread_root_id" = uuid::Uuid, Query, description = "Thread whose sessions to list")), responses((status = 200, description = "Sessions of the thread", body = [shared::types::Session]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_sessions(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Query(query): Query<ThreadSessions>,
) -> AppResult<Json<Vec<Session>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    Ok(Json(
        sessions::list_for_thread(&state, tenant_id, query.thread_root_id).await?,
    ))
}

#[utoipa::path(get, path = "/api/v1/sessions/{id}", tag = "sessions", params(("id" = uuid::Uuid, Path, description = "Session id")), responses((status = 200, description = "Session", body = shared::types::Session), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn get_session(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Session>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    Ok(Json(sessions::load(&state, tenant_id, id).await?))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/inputs", tag = "sessions", params(("id" = uuid::Uuid, Path, description = "Session id")), request_body = shared::types::CreateSessionInput, responses((status = 200, description = "Session with the note queued", body = shared::types::Session), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn post_session_input(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
    Json(payload): Json<CreateSessionInput>,
) -> AppResult<Json<Session>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    Ok(Json(
        sessions::append_note(&state, tenant_id, id, payload.text).await?,
    ))
}

#[utoipa::path(delete, path = "/api/v1/sessions/{id}/inputs/{input_id}", tag = "sessions", params(("id" = uuid::Uuid, Path, description = "Session id"), ("input_id" = uuid::Uuid, Path, description = "Queued input id")), responses((status = 200, description = "Session without that input", body = shared::types::Session), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn delete_session_input(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path((id, input_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<Session>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    Ok(Json(
        sessions::remove_input(&state, tenant_id, id, input_id).await?,
    ))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/answers", tag = "sessions", params(("id" = uuid::Uuid, Path, description = "Session id")), request_body = shared::types::CreateSessionInput, responses((status = 200, description = "Session resumed with the answer", body = shared::types::Session), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse), (status = 409, description = "The session is not waiting for an answer", body = shared::error::ErrorResponse)))]
pub async fn post_session_answer(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
    Json(payload): Json<CreateSessionInput>,
) -> AppResult<Json<Session>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    Ok(Json(
        sessions::answer(&state, tenant_id, id, auth.0, payload.text).await?,
    ))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/stop", tag = "sessions", params(("id" = uuid::Uuid, Path, description = "Session id")), responses((status = 200, description = "Session stopped", body = shared::types::Session), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn stop_session(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Session>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    Ok(Json(sessions::stop(&state, tenant_id, id).await?))
}
