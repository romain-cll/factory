//! Answering the question a session is waiting for: the text a person writes
//! becomes the result of the open call, and the question message in the thread
//! keeps it in its own payload, in the same transaction. One message carries the
//! exchange, so the thread shows a question and its answer in the same place.
//! The session is armed in the same transaction — `running`, a fresh
//! `execution_id`, no lease — and its wake job is enqueued before the commit,
//! so the answer and the resumption of the session are atomic (decision D1).

use chrono::Utc;
use sqlx::types::Json;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::{Message, Session, SessionStatus, WsEvent};

use super::{document, load, wake};
use crate::routes::AppState;
use crate::ws;

/// Resolves the pending call of a session in `waiting_user`, arms it for its
/// next execution and enqueues the wake job, all in one transaction.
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
           SET transcript = $3, status = 'running', error_code = NULL, error_message = NULL,
               execution_id = uuidv7(), lease_owner = NULL, lease_expires_at = NULL,
               last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id,
        document(&transcript)?
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;

    let written = answer_in_thread(
        &mut tx,
        tenant_id,
        row.channel_id,
        row.thread_root_id,
        session_id,
        account_id,
        &text,
    )
    .await?;
    wake::enqueue_wake(&mut tx, &state.queue, tenant_id, session_id).await?;
    tx.commit().await.map_err(AppError::Database)?;

    if let Some(message) = written {
        ws::push_event(
            &state.ws_hub,
            message.channel_id,
            &WsEvent::MessageUpdated {
                channel_id: message.channel_id,
                message,
            },
        );
    }
    load(state, tenant_id, session_id).await
}

/// Writes the answer into the payload of the question message the session is
/// waiting on, and returns that message so the caller can push it once the
/// transaction is sealed. A session with no thread keeps the answer in its
/// transcript only. The open question is the latest one without an answer, so a
/// session that asks several questions over its life updates the right message.
async fn answer_in_thread(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    channel_id: Option<Uuid>,
    thread_root_id: Option<Uuid>,
    session_id: Uuid,
    account_id: Uuid,
    text: &str,
) -> AppResult<Option<Message>> {
    let (Some(channel_id), Some(thread_root_id)) = (channel_id, thread_root_id) else {
        return Ok(None);
    };
    let message = sqlx::query_as!(
        Message,
        r#"UPDATE messages
           SET payload = jsonb_set(payload, '{answer}', $5)
           WHERE id = (
               SELECT id FROM messages
               WHERE tenant_id = $1 AND channel_id = $2 AND thread_root_id = $3
                 AND session_id = $4 AND kind = 'question'
                 AND payload -> 'answer' IS NULL
               ORDER BY created_at DESC
               LIMIT 1
           )
           RETURNING id, tenant_id, channel_id, thread_root_id, session_id,
                     actor_account_id, actor_agent_id, kind, body, payload, external_origin,
                     created_at"#,
        tenant_id,
        channel_id,
        thread_root_id,
        session_id,
        serde_json::json!({ "text": text, "by": account_id, "at": Utc::now() })
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    Ok(Some(message))
}
