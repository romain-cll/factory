//! Channels and messages: Discord-style list, and posting through the shared
//! posting service (`crate::messages`), which extracts the mentions `<@agent_id>`,
//! checks the mentioned agent's membership and wakes it in the same transaction
//! as the message. Deleting is a soft delete (`archived_at`): a channel keeps its
//! messages, and the channels of an archived category are left in place as orphans.

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    Json,
};
use uuid::Uuid;
use validator::Validate;

use std::collections::HashMap;

use shared::{
    error::{AppError, AppResult, ErrorCode},
    types::{
        Channel, CreateChannel, CreateMessage, Message, RenameChannel, ThreadDetail, ThreadRoot,
    },
};

use crate::messages::{self, Author, NewMessage};
use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

#[utoipa::path(get, path = "/api/v1/channels", tag = "channels", responses((status = 200, description = "Channels of the workspace", body = [shared::types::Channel]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_channels(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<Channel>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let channels = sqlx::query_as!(
        Channel,
        r#"SELECT id, tenant_id, kind, parent_id, name, is_private, created_at
           FROM channels
           WHERE tenant_id = $1 AND archived_at IS NULL
           ORDER BY CASE kind WHEN 'category' THEN 0 WHEN 'channel' THEN 1 ELSE 2 END, created_at"#,
        tenant_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(channels))
}

#[utoipa::path(post, path = "/api/v1/channels", tag = "channels", request_body = shared::types::CreateChannel, responses((status = 200, description = "Created channel", body = shared::types::Channel), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn create_channel(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<CreateChannel>,
) -> AppResult<Json<Channel>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;
    if let Err(detail) = payload.validate_shape() {
        return Err(AppError::coded(ErrorCode::Validation, 422, detail));
    }

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let channel = sqlx::query_as!(
        Channel,
        r#"INSERT INTO channels (tenant_id, kind, parent_id, name, is_private)
           VALUES ($1, $2, $3, $4, $5)
           RETURNING id, tenant_id, kind, parent_id, name, is_private, created_at"#,
        tenant_id,
        payload.kind,
        payload.parent_id,
        payload.name,
        payload.is_private.unwrap_or(false)
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(channel))
}

#[utoipa::path(patch, path = "/api/v1/channels/{id}", tag = "channels", params(("id" = uuid::Uuid, Path, description = "Channel id")), request_body = shared::types::RenameChannel, responses((status = 200, description = "Renamed channel", body = shared::types::Channel), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn rename_channel(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(channel_id): Path<Uuid>,
    Json(payload): Json<RenameChannel>,
) -> AppResult<Json<Channel>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let channel = sqlx::query_as!(
        Channel,
        r#"UPDATE channels SET name = $3
           WHERE tenant_id = $1 AND id = $2 AND archived_at IS NULL
           RETURNING id, tenant_id, kind, parent_id, name, is_private, created_at"#,
        tenant_id,
        channel_id,
        payload.name.trim()
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?;

    channel.map(Json).ok_or_else(|| {
        AppError::coded(
            ErrorCode::ChannelNotFound,
            404,
            format!("channel {channel_id} not found"),
        )
    })
}

#[utoipa::path(delete, path = "/api/v1/channels/{id}", tag = "channels", params(("id" = uuid::Uuid, Path, description = "Channel id")), responses((status = 204, description = "Archived"), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn delete_channel(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(channel_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let result = sqlx::query!(
        r#"UPDATE channels SET archived_at = now()
           WHERE tenant_id = $1 AND id = $2 AND archived_at IS NULL"#,
        tenant_id,
        channel_id
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    if result.rows_affected() == 0 {
        return Err(AppError::coded(
            ErrorCode::ChannelNotFound,
            404,
            format!("channel {channel_id} not found"),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/v1/channels/{id}/messages", tag = "channels", params(("id" = uuid::Uuid, Path, description = "Channel id")), responses((status = 200, description = "Root messages of the channel, with their thread size", body = [shared::types::ThreadRoot]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn list_messages(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(channel_id): Path<Uuid>,
) -> AppResult<Json<Vec<ThreadRoot>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let messages = sqlx::query_as!(
        Message,
        r#"SELECT id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id, actor_agent_id,
                  kind, body, payload, external_origin, created_at
           FROM messages
           WHERE tenant_id = $1 AND channel_id = $2 AND thread_root_id IS NULL
           ORDER BY created_at ASC
           LIMIT 200"#,
        tenant_id,
        channel_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;

    let counts = sqlx::query!(
        r#"SELECT thread_root_id AS "root_id!", count(*) AS "replies!"
           FROM messages
           WHERE tenant_id = $1 AND channel_id = $2 AND thread_root_id IS NOT NULL
           GROUP BY thread_root_id"#,
        tenant_id,
        channel_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    let replies: HashMap<Uuid, i64> = counts
        .into_iter()
        .map(|row| (row.root_id, row.replies))
        .collect();

    let threads = messages
        .into_iter()
        .map(|message| ThreadRoot {
            reply_count: replies.get(&message.id).copied().unwrap_or(0),
            message,
        })
        .collect();
    Ok(Json(threads))
}

#[utoipa::path(get, path = "/api/v1/threads/{id}", tag = "channels", params(("id" = uuid::Uuid, Path, description = "Root message id")), responses((status = 200, description = "Thread: root message and its replies", body = shared::types::ThreadDetail), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn get_thread(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(root_id): Path<Uuid>,
) -> AppResult<Json<ThreadDetail>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let message = sqlx::query_as!(
        Message,
        r#"SELECT id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id, actor_agent_id,
                  kind, body, payload, external_origin, created_at
           FROM messages
           WHERE tenant_id = $1 AND id = $2 AND thread_root_id IS NULL"#,
        tenant_id,
        root_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::NotFound,
            404,
            format!("thread {root_id} not found"),
        )
    })?;

    let replies = sqlx::query_as!(
        Message,
        r#"SELECT id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id, actor_agent_id,
                  kind, body, payload, external_origin, created_at
           FROM messages
           WHERE tenant_id = $1 AND thread_root_id = $2
           ORDER BY created_at ASC
           LIMIT 500"#,
        tenant_id,
        root_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;

    let reply_count = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM messages WHERE tenant_id = $1 AND thread_root_id = $2"#,
        tenant_id,
        root_id
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;

    Ok(Json(ThreadDetail {
        thread: ThreadRoot {
            message,
            reply_count,
        },
        replies,
    }))
}

#[utoipa::path(post, path = "/api/v1/channels/{id}/messages", tag = "channels", params(("id" = uuid::Uuid, Path, description = "Channel id")), request_body = shared::types::CreateMessage, responses((status = 200, description = "Posted message", body = shared::types::Message), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn post_message(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(channel_id): Path<Uuid>,
    Json(payload): Json<CreateMessage>,
) -> AppResult<Json<Message>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let posted = messages::post(
        &mut tx,
        &state.queue,
        tenant_id,
        NewMessage {
            channel_id,
            thread_root_id: payload.thread_root_id,
            author: Author::Account(auth.0),
            kind: "text",
            body: &payload.body,
        },
    )
    .await?;
    tx.commit().await.map_err(AppError::Database)?;
    messages::announce(&state, &posted).await;
    Ok(Json(posted.message))
}
