//! Waking a session: claim it, then spawn its execution. And the one door in —
//! a mention in the thread or a note written in the session both land in
//! `pending_inputs`, FIFO, and nothing else feeds a session.
//!
//! The transaction that writes an input also writes the status: a session born
//! with it, or revived from an idle one, is `running` at commit, and the caller
//! starts it right after. A session already in flight is left alone; its execution
//! drains the queue at its next tool boundary.

use chrono::Utc;
use sqlx::{types::Json, Postgres, Transaction};
use tokio::sync::mpsc;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::{Message, Session, SessionStatus};

use super::{broadcast, claim, document, load, SessionRow};
use crate::routes::AppState;

/// A session to start once the transaction that woke it is committed.
#[derive(Debug)]
pub struct StartRequest {
    pub tenant_id: Uuid,
    pub session_id: Uuid,
}

/// The one place that starts sessions: a dedicated task fed by a queue, so a
/// running execution never starts another one directly. Starting from inside an
/// execution would make the engine's futures reference themselves through the
/// spawn bound and break their `Send` evaluation. Receives requests and starts
/// them one by one; a start failure is logged, never propagated.
pub async fn dispatch_starts(state: AppState, mut rx: mpsc::Receiver<StartRequest>) {
    while let Some(request) = rx.recv().await {
        if let Err(error) = start(&state, request.tenant_id, request.session_id).await {
            tracing::error!(%error, session_id = %request.session_id, "failed to start a queued session");
        }
    }
}

/// Starts an execution when the session is idle or handable over. `None` means
/// it is already running under a fresh lease or waiting for a person: the inputs
/// stay queued and the execution in flight drains them at its next tool boundary,
/// which costs one turn, not one per input.
pub async fn wake(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
) -> AppResult<Option<Session>> {
    let Some(row) = claim(state, tenant_id, session_id).await? else {
        return Ok(None);
    };
    let Some(execution_id) = row.execution_id else {
        return Err(AppError::Internal(format!(
            "session {session_id} was claimed without an execution id"
        )));
    };
    let session = Session::from(row);
    launch(state, &session, execution_id).await?;
    Ok(Some(session))
}

/// Starts a session the waking transaction already wrote `running`: the row
/// carries a fresh `execution_id` and no lease yet, and this call adopts the
/// lease — one guarded `UPDATE` that only matches a `running` row no process
/// owns — then launches the execution with that `execution_id`. A row already
/// adopted, stopped or finished matches nothing and is left alone, so a
/// duplicate or late start request can never launch a second execution. A crash
/// between the commit and this call leaves a `running` session with no lease,
/// which the restart reconciliation turns into `failed(interrupted)` like any
/// other lost execution.
pub async fn start(state: &AppState, tenant_id: Uuid, session_id: Uuid) -> AppResult<()> {
    let row = sqlx::query_as!(
        SessionRow,
        r#"UPDATE agent_sessions
           SET lease_owner = $3,
               lease_expires_at = now() + $4,
               execution_id = COALESCE(execution_id, uuidv7())
           WHERE id = $1 AND tenant_id = $2 AND status = 'running' AND lease_owner IS NULL
           RETURNING id, tenant_id, channel_id, thread_root_id, agent_id, parent_session_id, trace_id,
                     kind, status AS "status: SessionStatus", error_code, error_message,
                     pending_inputs AS "pending_inputs: Json<Transcript>",
                     transcript AS "transcript: Json<Transcript>",
                     system_prompt, last_activity_at, created_at, archived_at, execution_id"#,
        session_id,
        tenant_id,
        state.lease.owner,
        state.lease.ttl_interval()
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?;
    let Some(row) = row else {
        return Ok(());
    };
    let Some(execution_id) = row.execution_id else {
        tracing::warn!(%session_id, "adopted a session without an execution id; not launching");
        return Ok(());
    };
    launch(state, &Session::from(row), execution_id).await
}

async fn launch(state: &AppState, session: &Session, execution_id: Uuid) -> AppResult<()> {
    let instructions = super::instructions(state, session.tenant_id, session).await?;
    broadcast(state, session);
    log_event(
        state,
        session,
        "session",
        "started",
        serde_json::json!({
            "agent_id": session.agent_id,
            "system_prompt_hash": shared::projection::instructions_fingerprint(&instructions),
        }),
    )
    .await?;
    let state = state.clone();
    let tenant_id = session.tenant_id;
    let session_id = session.id;
    tokio::spawn(async move {
        super::execute_session(state, tenant_id, session_id, execution_id).await;
    });
    Ok(())
}

/// Appends a mention to the queue of the session of `(thread, agent)`, creating
/// the session when that agent is mentioned there for the first time. Runs in the
/// transaction of the message: a message never exists without its session
/// knowing, and never the reverse. Returns the session to start once the commit is
/// through, `None` when one was already in flight and the text simply queued.
///
/// A session born or revived here is written `running` with a fresh
/// `execution_id` and no lease: rotating the id fences off any lingering task of
/// the previous execution, and the empty lease marks the row as waiting for the
/// dispatcher's `start`, which adopts it (a note written in that window cannot
/// claim it, so the window cannot start two executions).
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
                   execution_id = uuidv7(), lease_owner = NULL, lease_expires_at = NULL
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
