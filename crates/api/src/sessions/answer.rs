//! Answering the question a session is waiting for: the text a person writes
//! becomes the result of the open call, and is written in the thread as the answer
//! to the question, in the same transaction. The session then resumes with a fresh
//! execution.

use chrono::Utc;
use sqlx::types::Json;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::{Message, Session, SessionStatus, WsEvent};

use super::{document, load, wake};
use crate::routes::AppState;
use crate::ws;

/// Resolves the pending call of a session in `waiting_user`, then wakes it.
pub async fn answer(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    account_id: Uuid,
    text: String,
) -> AppResult<Session> {
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT status AS "status: SessionStatus",
                  channel_id,
                  thread_root_id,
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
    if row.status != SessionStatus::WaitingUser {
        return Err(AppError::coded(
            ErrorCode::SessionNotWaiting,
            409,
            format!("session {session_id} is not waiting for an answer"),
        ));
    }

    let mut transcript = row.transcript.0;
    let open = transcript.unanswered_calls();
    let [call] = open.as_slice() else {
        return Err(AppError::Internal(format!(
            "session {session_id} waits on {} calls, not one",
            open.len()
        )));
    };
    let entry = Entry::Tool {
        id: Uuid::new_v4(),
        at: Utc::now(),
        call_id: call.id.clone(),
        name: call.name.clone(),
        content: text.clone(),
        is_error: false,
    };
    transcript.entries.push(entry);
    transcript
        .validate()
        .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
    sqlx::query!(
        r#"UPDATE agent_sessions
           SET transcript = $3, status = 'done', error_code = NULL, error_message = NULL,
               last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id,
        document(&transcript)?
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;

    let written = match (row.channel_id, row.thread_root_id) {
        (Some(channel_id), Some(thread_root_id)) => Some(
            sqlx::query_as!(
                Message,
                r#"INSERT INTO messages
                       (tenant_id, channel_id, thread_root_id, session_id, actor_account_id, kind, body)
                   VALUES ($1, $2, $3, $4, $5, 'answer', $6)
                   RETURNING id, tenant_id, channel_id, thread_root_id, session_id,
                             actor_account_id, actor_agent_id, kind, body, external_origin,
                             created_at"#,
                tenant_id,
                channel_id,
                thread_root_id,
                session_id,
                account_id,
                text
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
    wake(state, tenant_id, session_id).await?;
    load(state, tenant_id, session_id).await
}
