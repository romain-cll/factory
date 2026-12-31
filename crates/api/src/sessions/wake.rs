//! Waking a session: arm it in the transaction that writes the input, and
//! enqueue the durable wake job in the same transaction. And the one door in —
//! a mention in the thread or a note written in the session both land in
//! `pending_inputs`, FIFO, and nothing else feeds a session.
//!
//! The transaction that writes an input also arms the session: a session born
//! with it, or revived from an idle one, is `running` at commit with a fresh
//! `execution_id` and no lease, and its wake job is enqueued before the commit.
//! The worker role dequeues the job and adopts the armed row (see
//! [`super::claim`]). A session already in flight is left alone; its execution
//! drains the queue at its next tool boundary.

use chrono::Utc;
use sqlx::{types::Json, Postgres, Transaction};
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::{Message, Session};

use super::{document, load};
use crate::routes::AppState;

/// Enqueues the durable wake job of an armed session, inside the transaction
/// that armed it, and logs the `session/queued` event in the same transaction:
/// a committed wake always has its job and its log (decision D1), and the
/// queued timestamp always precedes the `session/started` the worker writes,
/// however fast it dequeues. The attempt counter is 1: this is the original
/// wake of a fresh execution — replays are re-enqueued by the boot
/// reconciliation with the replay they arm (roadmap step 6).
pub(crate) async fn enqueue_wake(
    tx: &mut Transaction<'_, Postgres>,
    queue: &str,
    tenant_id: Uuid,
    session_id: Uuid,
) -> AppResult<()> {
    crate::queue::enqueue(
        tx,
        queue,
        &crate::queue::WakeJob {
            tenant_id,
            session_id,
            attempt: 1,
        },
    )
    .await?;
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, session_id, trace_id, actor_agent_id, category, type, data)
           SELECT tenant_id, channel_id, id, trace_id, agent_id, 'session', 'queued', $3
           FROM agent_sessions
           WHERE tenant_id = $1 AND id = $2"#,
        tenant_id,
        session_id,
        serde_json::json!({})
    )
    .execute(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

/// Appends a mention to the queue of the session of `(thread, agent)`, creating
/// the session when that agent is mentioned there for the first time. Runs in the
/// transaction of the message: a message never exists without its session
/// knowing, and never the reverse. Returns the session that was armed (born or
/// revived), for the caller to enqueue its wake job in the same transaction,
/// `None` when one was already in flight and the text simply queued.
///
/// A session born or revived here is written `running` with a fresh
/// `execution_id`, no lease and a zeroed replay counter: rotating the id fences
/// off any lingering task of the previous execution, the empty lease marks the
/// row as armed, waiting for the worker that dequeues its job to adopt it (a
/// note written in that window cannot claim it, so the window cannot start two
/// executions), and the poison pill (D6) counts replays per execution, not per
/// session — a new execution gets a fresh replay budget.
pub async fn enqueue_mention(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: Uuid,
    agent_id: Uuid,
    message: &Message,
) -> AppResult<Option<Uuid>> {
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
        let revived = sqlx::query_scalar!(
            r#"UPDATE agent_sessions
               SET status = 'running', error_code = NULL, error_message = NULL,
                   execution_id = uuidv7(), lease_owner = NULL, lease_expires_at = NULL,
                   replay_attempts = 0
               WHERE id = $1 AND tenant_id = $2 AND status IN ('done', 'cancelled', 'failed')
               RETURNING id"#,
            row.id,
            tenant_id
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(AppError::Database)?;
        return Ok(revived);
    }

    let mut queue = Transcript::new();
    queue.entries.push(entry);
    let session_id = sqlx::query_scalar!(
        r#"INSERT INTO agent_sessions
               (tenant_id, channel_id, thread_root_id, agent_id, trace_id, kind, status, pending_inputs, execution_id)
           VALUES ($1, $2, $3, $4, uuidv7(), 'agent', 'running', $5, uuidv7())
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
    Ok(Some(session_id))
}

/// Queues a note written straight into the session, arming it when it is idle
/// and enqueueing its wake job in the same transaction. Same queue as a
/// mention: the two paths differ only in where the text came from. A session
/// already in flight (or waiting for a person) simply queues the note; the
/// execution in flight drains it at its next tool boundary, and an answer
/// arms the waiting session with the note already queued.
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
    let armed = sqlx::query_scalar!(
        r#"UPDATE agent_sessions
           SET status = 'running', error_code = NULL, error_message = NULL,
               execution_id = uuidv7(), lease_owner = NULL, lease_expires_at = NULL,
               replay_attempts = 0
           WHERE id = $1 AND tenant_id = $2 AND status IN ('done', 'cancelled', 'failed')
           RETURNING id"#,
        session_id,
        tenant_id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    if armed.is_some() {
        enqueue_wake(&mut tx, &state.queue, tenant_id, session_id).await?;
    }
    tx.commit().await.map_err(AppError::Database)?;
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

/// The same fact, for a caller that holds only the ids of the session: the event
/// reads the channel, trace and agent straight from `agent_sessions` in the same
/// insert, so no `Session` is loaded. A session that no longer exists writes
/// nothing. Never the prompt nor the answer.
pub(crate) async fn log_event_of(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    category: &str,
    event_type: &str,
    data: serde_json::Value,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, session_id, trace_id, actor_agent_id, category, type, data)
           SELECT tenant_id, channel_id, id, trace_id, agent_id, $3, $4, $5
           FROM agent_sessions
           WHERE tenant_id = $1 AND id = $2"#,
        tenant_id,
        session_id,
        category,
        event_type,
        data
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

/// Logs the close of an execution: how it ended, never what it said. The status
/// is the one the row now carries; the error code rides along when the close was
/// a failure. Callers treat a failure as log-and-move-on: observability must
/// never change the outcome it observes.
pub(crate) async fn log_finished(state: &AppState, session: &Session) -> AppResult<()> {
    let mut data = serde_json::json!({ "status": session.status });
    if let Some(code) = &session.error_code {
        data["error_code"] = serde_json::json!(code);
    }
    log_event(state, session, "session", "finished", data).await
}
