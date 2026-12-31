//! The only writer of `transcript`. An execution appends what a turn produced,
//! then moves the whole queue in at the tool-call boundary, in one transaction
//! under the row lock: concurrent inputs are never lost nor reordered, and the
//! queue never reaches a provider on its own.

use chrono::Utc;
use sqlx::types::Json;

use super::document;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::SessionStatus;

use crate::routes::AppState;

/// What one write left behind: the document the next projection reads, and how
/// many inputs are still waiting for their turn.
pub struct Committed {
    pub transcript: Transcript,
    pub queued: usize,
}

/// Appends entries without touching the queue: the turn of the assistant, or the
/// results of its calls.
pub async fn commit_entries(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    entries: Vec<Entry>,
) -> AppResult<Committed> {
    commit(state, tenant_id, session_id, entries, false).await
}

/// Appends the results of the calls and moves the queue into the transcript, so
/// the next request carries the three inputs of a burst as one turn.
pub async fn commit_and_drain(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    entries: Vec<Entry>,
) -> AppResult<Committed> {
    commit(state, tenant_id, session_id, entries, true).await
}

async fn commit(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    entries: Vec<Entry>,
    drain: bool,
) -> AppResult<Committed> {
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT status AS "status: SessionStatus",
                  transcript AS "transcript: Json<Transcript>",
                  pending_inputs AS "pending_inputs: Json<Transcript>"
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

    let mut transcript = row.transcript.0;
    let mut queue = row.pending_inputs.0;
    if !matches!(
        row.status,
        SessionStatus::Running | SessionStatus::WaitingUser
    ) {
        return Err(AppError::coded(
            ErrorCode::SessionNotFound,
            409,
            format!("session {session_id} is not in flight"),
        ));
    }
    transcript.entries.extend(entries);
    if drain {
        transcript
            .drain(&mut queue)
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }
    transcript
        .validate()
        .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
    sqlx::query!(
        r#"UPDATE agent_sessions
           SET transcript = $3, pending_inputs = $4, last_activity_at = $5
           WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id,
        document(&transcript)?,
        document(&queue)?,
        Utc::now()
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    let queued = queue.entries.len();
    tx.commit().await.map_err(AppError::Database)?;
    Ok(Committed { transcript, queued })
}

/// Keeps what a stopped turn had already written. The stop wrote `cancelled`
/// first, so this is the only writer of a stopped session, and it appends a lone
/// `assistant` entry: the calls of that turn were closed by the stop itself.
pub async fn commit_stopped(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    text: String,
) -> AppResult<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT status AS "status: SessionStatus",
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
    if row.status != SessionStatus::Cancelled {
        return Ok(());
    }
    let mut transcript = row.transcript.0;
    transcript.entries.push(Entry::Assistant {
        id: Uuid::new_v4(),
        at: Utc::now(),
        text,
        calls: Vec::new(),
    });
    transcript
        .validate()
        .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
    sqlx::query!(
        r#"UPDATE agent_sessions SET transcript = $3, last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id,
        document(&transcript)?
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;
    Ok(())
}

/// Closes the calls a dead incarnation left open (docs/architecture-execution.md,
/// D6): a relayed execution re-asks the model from the transcript its previous
/// incarnation was writing, and a provider refuses a dangling tool call, so the
/// open calls are closed with error results before the first projection. Runs in
/// one transaction under the row lock, so the close cannot race a concurrent
/// writer, and only when the row is still `running` — a stop owns the transcript
/// of a cancelled row. No open call means no write: a normal execution start
/// costs the read it already does.
pub async fn close_open_calls(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
) -> AppResult<()> {
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT status AS "status: SessionStatus",
                  transcript AS "transcript: Json<Transcript>"
           FROM agent_sessions WHERE id = $1 AND tenant_id = $2 FOR UPDATE"#,
        session_id,
        tenant_id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    let Some(row) = row else {
        tx.rollback().await.map_err(AppError::Database)?;
        return Ok(());
    };
    if row.status != SessionStatus::Running {
        tx.rollback().await.map_err(AppError::Database)?;
        return Ok(());
    }
    let mut transcript = row.transcript.0;
    if transcript.close_unanswered("interrupted", Utc::now()) == 0 {
        tx.rollback().await.map_err(AppError::Database)?;
        return Ok(());
    }
    transcript
        .validate()
        .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
    sqlx::query!(
        r#"UPDATE agent_sessions SET transcript = $3, last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id,
        document(&transcript)?
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;
    Ok(())
}
