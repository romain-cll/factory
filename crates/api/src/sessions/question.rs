//! What a session asks a person. The question enters the thread as a message and
//! the session stops in `waiting_user`, in one transaction: a question nobody can
//! read is not a question, and the message is the trace the workspace keeps while
//! the session itself stays the state.

use chrono::Utc;
use sqlx::types::Json;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::{Message, SessionStatus, WsEvent};

use super::{broadcast, document, load};
use crate::routes::AppState;
use crate::ws;

/// Appends the turn that asks, writes the question in the thread, and stops the
/// session. A session without a destination (an automatic wake) keeps the question
/// in its transcript only: there is nothing to write it in yet.
pub async fn wait_for_a_person(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    entry: Entry,
    question: &str,
) -> AppResult<()> {
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT status AS "status: SessionStatus",
                  channel_id,
                  thread_root_id,
                  agent_id,
                  transcript AS "transcript: Json<Transcript>"
           FROM agent_sessions WHERE id = $1 AND tenant_id = $2 FOR UPDATE"#,
        session_id,
        tenant_id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::SessionNotFound,
            404,
            format!("session {session_id} not found"),
        )
    })?;
    if row.status != SessionStatus::Running {
        return Err(AppError::coded(
            ErrorCode::SessionNotFound,
            409,
            format!("session {session_id} is not in flight"),
        ));
    }

    let mut transcript = row.transcript.0;
    transcript.entries.push(entry);
    transcript
        .validate()
        .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
    sqlx::query!(
        r#"UPDATE agent_sessions
           SET transcript = $3, status = 'waiting_user', error_code = NULL,
               error_message = NULL, last_activity_at = $4
           WHERE id = $1 AND tenant_id = $2 AND status = 'running'"#,
        session_id,
        tenant_id,
        document(&transcript)?,
        Utc::now()
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;

    let written = match (row.channel_id, row.thread_root_id) {
        (Some(channel_id), Some(thread_root_id)) => Some(
            sqlx::query_as!(
                Message,
                r#"INSERT INTO messages
                       (tenant_id, channel_id, thread_root_id, session_id, actor_agent_id, kind, body)
                   VALUES ($1, $2, $3, $4, $5, 'question', $6)
                   RETURNING id, tenant_id, channel_id, thread_root_id, session_id,
                             actor_account_id, actor_agent_id, kind, body, payload, external_origin,
                             created_at"#,
                tenant_id,
                channel_id,
                thread_root_id,
                session_id,
                row.agent_id,
                question
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(AppError::Database)?,
        ),
        _ => None,
    };
    tx.commit().await.map_err(AppError::Database)?;

    if let Some(message) = written {
        ws::push_event(
            &state.ws_hub,
            message.channel_id,
            &WsEvent::MessageCreated {
                channel_id: message.channel_id,
                message,
            },
        );
    }
    let session = load(state, tenant_id, session_id).await?;
    broadcast(state, &session);
    Ok(())
}
