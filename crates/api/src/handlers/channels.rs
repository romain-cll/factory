//! Channels and messages: Discord-style list, post with server-side mention
//! extraction. A mention `<@agent_id>` wakes the agent (background run) and is
//! broadcast on the channel's WebSocket room, like every new message.
//! Deleting is a soft delete (`archived_at`): a channel keeps its messages, and
//! the channels of an archived category are left in place as orphans.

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
        WsEvent,
    },
};

use crate::handlers::runs::spawn_agent_run;
use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;
use crate::ws;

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
        r#"SELECT id, tenant_id, channel_id, thread_root_id, run_id, actor_account_id, actor_agent_id,
                  kind, body, external_origin, created_at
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
        r#"SELECT id, tenant_id, channel_id, thread_root_id, run_id, actor_account_id, actor_agent_id,
                  kind, body, external_origin, created_at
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
        r#"SELECT id, tenant_id, channel_id, thread_root_id, run_id, actor_account_id, actor_agent_id,
                  kind, body, external_origin, created_at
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

    let channel = sqlx::query!(
        r#"SELECT id FROM channels WHERE id = $1 AND tenant_id = $2 AND archived_at IS NULL"#,
        channel_id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::coded(ErrorCode::ChannelNotFound, 404, "channel not found"))?;

    let message = sqlx::query_as!(
        Message,
        r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, actor_account_id, kind, body)
           VALUES ($1, $2, $3, $4, 'text', $5)
           RETURNING id, tenant_id, channel_id, thread_root_id, run_id, actor_account_id, actor_agent_id,
                     kind, body, external_origin, created_at"#,
        tenant_id,
        channel.id,
        payload.thread_root_id,
        auth.0,
        payload.body
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;

    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, actor_account_id, category, type, data)
           VALUES ($1, $2, $3, 'message', 'posted', $4)"#,
        tenant_id,
        channel.id,
        auth.0,
        serde_json::json!({ "message_id": message.id })
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    ws::push_event(
        &state.ws_hub,
        channel.id,
        &WsEvent::MessageCreated {
            channel_id: channel.id,
            message: message.clone(),
        },
    );

    wake_mentioned_agents(&state, tenant_id, channel.id, &message).await;

    Ok(Json(message))
}

/// Posts a message authored by an agent (e.g. a run's answer) and broadcasts it.
pub(crate) async fn post_agent_message(
    state: &AppState,
    tenant_id: Uuid,
    channel_id: Uuid,
    thread_root_id: Option<Uuid>,
    agent_id: Uuid,
    run_id: Uuid,
    body: &str,
) -> AppResult<Message> {
    let message = sqlx::query_as!(
        Message,
        r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, run_id, actor_agent_id, kind, body)
           VALUES ($1, $2, $3, $4, $5, 'text', $6)
           RETURNING id, tenant_id, channel_id, thread_root_id, run_id, actor_account_id, actor_agent_id,
                     kind, body, external_origin, created_at"#,
        tenant_id,
        channel_id,
        thread_root_id,
        Some(run_id),
        agent_id,
        body
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;

    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, actor_agent_id, category, type, data)
           VALUES ($1, $2, $3, 'message', 'posted', $4)"#,
        tenant_id,
        channel_id,
        agent_id,
        serde_json::json!({ "message_id": message.id })
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    ws::push_event(
        &state.ws_hub,
        channel_id,
        &WsEvent::MessageCreated {
            channel_id,
            message: message.clone(),
        },
    );
    Ok(message)
}

/// Extracts `<@agent_id>` mentions, stores them, and wakes each mentioned agent
/// with a background run on this channel (first workspace key as provider key).
async fn wake_mentioned_agents(
    state: &AppState,
    tenant_id: Uuid,
    channel_id: Uuid,
    message: &Message,
) {
    for agent_id in extract_mentions(&message.body) {
        let agent_exists = sqlx::query_scalar!(
            r#"SELECT id FROM agents WHERE id = $1 AND tenant_id = $2 AND archived_at IS NULL"#,
            agent_id,
            tenant_id
        )
        .fetch_optional(&state.pool)
        .await;
        let Ok(Some(_)) = agent_exists else {
            continue;
        };

        let key = sqlx::query_scalar!(
            r#"SELECT id FROM secrets WHERE tenant_id = $1 ORDER BY updated_at LIMIT 1"#,
            tenant_id
        )
        .fetch_optional(&state.pool)
        .await;
        let Ok(Some(key_id)) = key else {
            tracing::warn!(channel = %channel_id, "mention but no workspace key, agent not woken");
            continue;
        };

        match spawn_agent_run(state, tenant_id, agent_id, message, key_id).await {
            Ok(_run) => {}
            Err(e) => tracing::error!(error = %e, "failed to wake mentioned agent"),
        }
    }
}

/// Extracts agent ids from `<@uuid>` mentions in a message body.
fn extract_mentions(body: &str) -> Vec<Uuid> {
    let mut ids = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("<@") {
        let after = &rest[start + 2..];
        let Some(end) = after.find('>') else {
            break;
        };
        if let Ok(id) = Uuid::parse_str(&after[..end]) {
            ids.push(id);
        }
        rest = &after[end + 1..];
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::extract_mentions;
    use uuid::Uuid;

    const FIRST: &str = "01a25f89-e729-77d3-80f6-a76828d5f961";
    const SECOND: &str = "01a25f89-e723-7709-9885-cce0c39c0861";

    #[test]
    fn reads_a_single_mention() {
        let body = format!("hello <@{FIRST}> how are you");
        assert_eq!(
            extract_mentions(&body),
            vec![Uuid::parse_str(FIRST).unwrap()]
        );
    }

    #[test]
    fn reads_several_mentions_in_order() {
        let body = format!("<@{FIRST}> and <@{SECOND}>");
        assert_eq!(
            extract_mentions(&body),
            vec![
                Uuid::parse_str(FIRST).unwrap(),
                Uuid::parse_str(SECOND).unwrap()
            ]
        );
    }

    #[test]
    fn ignores_a_handle_typed_by_hand() {
        assert_eq!(extract_mentions("@poete hi"), Vec::<Uuid>::new());
    }

    #[test]
    fn ignores_a_truncated_or_invalid_token() {
        assert_eq!(extract_mentions(&format!("<@{FIRST}")), Vec::<Uuid>::new());
        assert_eq!(extract_mentions("<@nobody>"), Vec::<Uuid>::new());
    }
}
