//! What a session says to the workspace. The answer lands in its thread and the
//! message carries the session that wrote it, so the channel links back to the
//! reasoning. Done in the same transaction as `status = 'done'`: a published
//! answer and a finished session are one fact.

use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::types::{Message, Session, WsEvent};

use super::{broadcast, load};
use crate::routes::AppState;
use crate::ws;

/// Publishes the turn's text and closes the session. An empty text still closes
/// it, without a message: a session always ends, only its words are optional.
pub async fn publish(
    state: &AppState,
    tenant_id: Uuid,
    session: &Session,
    text: &str,
) -> AppResult<()> {
    let Some(channel_id) = session.channel_id else {
        return Err(AppError::coded(
            ErrorCode::MissingDestination,
            409,
            format!("session {} has no destination", session.id),
        ));
    };
    let Some(thread_root_id) = session.thread_root_id else {
        return Err(AppError::coded(
            ErrorCode::MissingDestination,
            409,
            format!("session {} has no thread to answer in", session.id),
        ));
    };

    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let body = text.trim();
    let message = if body.is_empty() {
        None
    } else {
        let message = sqlx::query_as!(
            Message,
            r#"INSERT INTO messages (tenant_id, channel_id, thread_root_id, session_id, actor_agent_id, kind, body)
               VALUES ($1, $2, $3, $4, $5, 'text', $6)
               RETURNING id, tenant_id, channel_id, thread_root_id, session_id, actor_account_id,
                         actor_agent_id, kind, body, external_origin, created_at"#,
            tenant_id,
            channel_id,
            thread_root_id,
            session.id,
            session.agent_id,
            body
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(AppError::Database)?;
        sqlx::query!(
            r#"INSERT INTO events (tenant_id, channel_id, session_id, trace_id, actor_agent_id, category, type, data)
               VALUES ($1, $2, $3, $4, $5, 'message', 'posted', $6)"#,
            tenant_id,
            channel_id,
            session.id,
            session.trace_id,
            session.agent_id,
            serde_json::json!({ "message_id": message.id })
        )
        .execute(&mut *tx)
        .await
        .map_err(AppError::Database)?;
        Some(message)
    };

    let closed = sqlx::query_scalar!(
        r#"UPDATE agent_sessions
           SET status = 'done', error_code = NULL, error_message = NULL, last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2 AND status = 'running'
           RETURNING id"#,
        session.id,
        tenant_id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    if closed.is_none() {
        return Ok(());
    }
    tx.commit().await.map_err(AppError::Database)?;

    if let Some(message) = message {
        ws::push_event(
            &state.ws_hub,
            channel_id,
            &WsEvent::MessageCreated {
                channel_id,
                message,
            },
        );
    }
    let session = load(state, tenant_id, session.id).await?;
    broadcast(state, &session);
    Ok(())
}
