//! What a session says to the workspace. The message lands in the thread of the
//! session and carries the session that wrote it, so a thread links back to the
//! reasoning. Publishing does not end anything: a session may say several things in
//! one execution, and the end of an execution is `done`, written elsewhere.

use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::types::{Message, Session, WsEvent};

use crate::routes::AppState;
use crate::ws;

/// Writes one message in the thread of the session, and logs it. Returns the
/// message, so the caller can push it to the room once the transaction is sealed.
pub async fn publish_message(
    state: &AppState,
    tenant_id: Uuid,
    session: &Session,
    text: &str,
) -> AppResult<Message> {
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
        text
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
        serde_json::json!({ "message_id": message.id, "chars": message.body.chars().count() })
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;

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
