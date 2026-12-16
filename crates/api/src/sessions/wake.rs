//! Waking a session: claim it, then spawn its execution. And the one door in —
//! a mention in the thread or a note written in the session both land in
//! `pending_inputs`, FIFO, and nothing else feeds a session.

use chrono::Utc;
use sqlx::{types::Json, Postgres, Transaction};
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::{Message, Session};

use super::{broadcast, claim, document, load};
use crate::routes::AppState;

/// Starts an execution when the session is idle. `None` means it is already
/// running or waiting for a person: the inputs stay queued and the execution in
/// flight drains them at its next tool boundary, which costs one turn, not one
/// per input.
pub async fn wake(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
) -> AppResult<Option<Session>> {
    let Some(session) = claim(state, tenant_id, session_id).await? else {
        return Ok(None);
    };
    broadcast(state, &session);
    log_event(
        state,
        &session,
        "session",
        "started",
        serde_json::json!({ "agent_id": session.agent_id }),
    )
    .await?;
    let state = state.clone();
    tokio::spawn(async move { super::execute_session(state, tenant_id, session_id).await });
    Ok(Some(session))
}

/// Appends a mention to the queue of the session of `(thread, agent)`, creating
/// the session when that agent is mentioned there for the first time. Runs in the
/// transaction of the message: a message never exists without its session
/// knowing, and never the reverse. Returns the session id to wake.
pub async fn enqueue_mention(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    agent_id: Uuid,
    message: &Message,
) -> AppResult<Uuid> {
    let thread_root_id = message.thread_root_id.unwrap_or(message.id);
    let entry = Entry::User {
        id: message.id,
        at: message.created_at,
        text: message.body.clone(),
    };
    let existing = sqlx::query!(
        r#"SELECT id, pending_inputs AS "pending_inputs: Json<Transcript>"
           FROM agent_sessions
           WHERE tenant_id = $1 AND thread_root_id = $2 AND agent_id = $3 AND archived_at IS NULL
           FOR UPDATE"#,
        tenant_id,
        thread_root_id,
        agent_id
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(AppError::Database)?;

    if let Some(row) = existing {
        let mut queue = row.pending_inputs.0;
        queue.entries.push(entry);
        sqlx::query!(
            r#"UPDATE agent_sessions SET pending_inputs = $2, last_activity_at = now()
               WHERE id = $1 AND tenant_id = $3"#,
            row.id,
            document(&queue)?,
            tenant_id
        )
        .execute(&mut **tx)
        .await
        .map_err(AppError::Database)?;
        return Ok(row.id);
    }

    let mut queue = Transcript::new();
    queue.entries.push(entry);
    let session_id = sqlx::query_scalar!(
        r#"INSERT INTO agent_sessions
               (tenant_id, channel_id, thread_root_id, agent_id, trace_id, kind, status, pending_inputs)
           VALUES ($1, $2, $3, $4, uuidv7(), 'agent', 'queued', $5)
           RETURNING id"#,
        tenant_id,
        message.channel_id,
        thread_root_id,
        agent_id,
        document(&queue)?
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    Ok(session_id)
}

/// Queues a note written straight into the session, then wakes it. Same queue as
/// a mention: the two paths differ only in where the text came from.
pub async fn append_note(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    text: String,
) -> AppResult<Session> {
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT pending_inputs AS "pending_inputs: Json<Transcript>"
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
    let mut queue = row.pending_inputs.0;
    queue.entries.push(Entry::User {
        id: Uuid::new_v4(),
        at: Utc::now(),
        text,
    });
    sqlx::query!(
        r#"UPDATE agent_sessions SET pending_inputs = $2, last_activity_at = now()
           WHERE id = $1 AND tenant_id = $3"#,
        session_id,
        document(&queue)?,
        tenant_id
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;
    wake(state, tenant_id, session_id).await?;
    load(state, tenant_id, session_id).await
}

/// Logs a business fact of the session. Never the prompt nor the answer.
pub(crate) async fn log_event(
    state: &AppState,
    session: &Session,
    category: &str,
    event_type: &str,
    data: serde_json::Value,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, session_id, trace_id, actor_agent_id, category, type, data)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
        session.tenant_id,
        session.channel_id,
        session.id,
        session.trace_id,
        session.agent_id,
        category,
        event_type,
        data
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}
