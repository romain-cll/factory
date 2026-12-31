//! Agent sessions: the engine behind them. A session is the provider
//! conversation of one agent in one thread; it owns its transcript, the queue of
//! what it was told and has not integrated yet, and its status. It runs one
//! execution at a time, so the row is the whole state of the execution.

mod answer;
mod boot;
mod drain;
mod execute;
mod inputs;
mod lease;
mod question;
mod stop;
#[cfg(test)]
mod tests;
mod wake;

pub use answer::answer;
pub use boot::reconcile;
pub use execute::execute_session;
pub use inputs::remove_input;
pub use lease::Lease;
pub use question::wait_for_a_person;
pub use stop::{stop, Aborts};
pub use wake::{append_note, enqueue_mention};

pub(crate) use lease::spawn_heartbeat;
pub(crate) use wake::enqueue_wake;
pub(crate) use wake::{log_event, log_event_of};

pub(crate) use execute::first_line;

use chrono::{DateTime, Utc};
use sqlx::types::Json;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::Transcript;
use shared::types::{Session, SessionStatus};

use crate::routes::AppState;

/// `agent_sessions` as sqlx reads it. The two documents come back as
/// `Json<Transcript>` so the shared type stays free of the driver. Of the lease
/// columns (docs/architecture-execution.md, D5), only `execution_id` is read
/// here — the fence every execution threads — and it is never mapped into the
/// public `Session`: the lease columns are engine state, and the other three
/// (`lease_owner`, `lease_expires_at`, `replay_attempts`) are written by the
/// claims, adoptions and heartbeats, enforced by the claim (the poison pill,
/// D6) and read by the reconciliation and the tests straight from the database.
pub(crate) struct SessionRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub channel_id: Option<Uuid>,
    pub thread_root_id: Option<Uuid>,
    pub agent_id: Uuid,
    pub parent_session_id: Option<Uuid>,
    pub trace_id: Option<Uuid>,
    pub kind: String,
    pub status: SessionStatus,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub pending_inputs: Json<Transcript>,
    pub transcript: Json<Transcript>,
    pub system_prompt: Option<String>,
    pub last_activity_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
    pub execution_id: Option<Uuid>,
}

impl From<SessionRow> for Session {
    fn from(row: SessionRow) -> Self {
        Self {
            id: row.id,
            tenant_id: row.tenant_id,
            channel_id: row.channel_id,
            thread_root_id: row.thread_root_id,
            agent_id: row.agent_id,
            parent_session_id: row.parent_session_id,
            trace_id: row.trace_id,
            kind: row.kind,
            status: row.status,
            error_code: row.error_code,
            error_message: row.error_message,
            pending_inputs: row.pending_inputs.0,
            transcript: row.transcript.0,
            system_prompt: row.system_prompt,
            last_activity_at: row.last_activity_at,
            created_at: row.created_at,
            archived_at: row.archived_at,
        }
    }
}

/// One session of the workspace.
pub async fn load(state: &AppState, tenant_id: Uuid, session_id: Uuid) -> AppResult<Session> {
    let row = sqlx::query_as!(
        SessionRow,
        r#"SELECT id, tenant_id, channel_id, thread_root_id, agent_id, parent_session_id, trace_id,
                  kind, status AS "status: SessionStatus", error_code, error_message,
                  pending_inputs AS "pending_inputs: Json<Transcript>",
                  transcript AS "transcript: Json<Transcript>",
                  system_prompt, last_activity_at, created_at, archived_at, execution_id
           FROM agent_sessions WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::SessionNotFound,
            404,
            format!("session {session_id} not found"),
        )
    })?;
    Ok(row.into())
}

/// The sessions of one thread, one per agent.
pub async fn list_for_thread(
    state: &AppState,
    tenant_id: Uuid,
    thread_root_id: Uuid,
) -> AppResult<Vec<Session>> {
    let rows = sqlx::query_as!(
        SessionRow,
        r#"SELECT id, tenant_id, channel_id, thread_root_id, agent_id, parent_session_id, trace_id,
                  kind, status AS "status: SessionStatus", error_code, error_message,
                  pending_inputs AS "pending_inputs: Json<Transcript>",
                  transcript AS "transcript: Json<Transcript>",
                  system_prompt, last_activity_at, created_at, archived_at, execution_id
           FROM agent_sessions
           WHERE tenant_id = $1 AND thread_root_id = $2 AND archived_at IS NULL
           ORDER BY created_at"#,
        tenant_id,
        thread_root_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(rows.into_iter().map(Session::from).collect())
}

/// A document as the jsonb column writes it. Reads come back typed, writes go
/// through the driver's own JSON value.
pub(crate) fn document(value: &Transcript) -> AppResult<serde_json::Value> {
    serde_json::to_value(value)
        .map_err(|e| AppError::Internal(format!("a transcript is not serializable: {e}")))
}

/// Pushes the new state of a session to its channel room, through the
/// database: a hint sent on the ws channel, fetched back and pushed by
/// the api role's LISTEN loop ([`crate::notify`], D8) — so a worker-originated
/// update reaches the api's rooms in a split deployment. A session without a
/// channel yet (an automatic wake) has nobody to tell.
pub(crate) async fn broadcast(state: &AppState, session: &Session) {
    crate::notify::emit_session_updated(state, session).await;
}

/// The outcome of one claim (docs/architecture-execution.md, D5 and D6). Every
/// outcome is explicit so the worker cannot mistake a refused or poisoned claim
/// for a claimed execution.
pub(crate) enum ClaimOutcome {
    /// The execution is this process's: the row carries its `execution_id`.
    Claimed(SessionRow),
    /// Another worker holds a fresh lease, or the row is idle: no execution
    /// starts. The worker keeps or deletes the job by the row's status.
    Refused,
    /// The poison pill (D6): the handover would exceed the replay bound, so the
    /// session is failed with `session.replay_exhausted` and the room is
    /// notified. The job is consumed — no redelivery may retry a failed session.
    Poisoned(Session),
}

/// The clean English detail of a poisoned session. The desktop shows only the
/// translated `error_code`; this rides along for logs and tests.
const REPLAY_EXHAUSTED: &str =
    "the session was interrupted too many times and could not be replayed";

/// Claims a session for an execution: two guarded `UPDATE`s (docs/architecture-
/// execution.md, D5 and D6), each re-checked against the latest row version
/// under the row lock, so the pair is race-safe at N workers.
///
/// (a) **Poison pill** (first `UPDATE`): a `running` row whose lease EXPIRED
/// and whose `replay_attempts` already reached the bound (`Lease::max_replays`)
/// is failed with `session.replay_exhausted` instead of being handed over —
/// fail-fast at claim time, no extra queue cycle. The room is notified through
/// the WS fan-out and a `session/finished` event is logged, like any close.
///
/// (b) **Adopt**: a `running` row with no lease owner is *armed* — the transaction
/// that woke it (a mention, a note, an answer) wrote it `running` with a fresh
/// `execution_id` and enqueued its wake job in the same transaction. The worker
/// that dequeues the job adopts it: this process takes the lease and runs that
/// execution. The replay counter is untouched: an adoption is not a replay.
///
/// (c) **Handover**: a `running` row whose lease EXPIRED and whose replay count
/// is still under the bound is handed over: the SAME `execution_id` is kept — a
/// relay continues the execution, it is not a new one — this process takes over
/// the lease, and `replay_attempts` is incremented. The handover that would
/// exceed the bound never reaches this branch: (a) failed the row first, and
/// this `UPDATE`'s own guard refuses it too, so no race between the two
/// statements can slip a replay past the bound.
///
/// A `running` row with a fresh lease returns no row: someone owns it. An idle
/// row (`done`, `cancelled`, `failed`) is **not** claimable either: every job is
/// enqueued by a transaction that already armed its row, so a job that finds an
/// idle row is stale — its execution finished, was cancelled, or waits for a
/// person — and the worker deletes it instead of starting a new execution (see
/// [`crate::worker`]). This is what keeps a redelivered job from resurrecting a
/// cancelled session or re-running a finished one, and what makes a duplicated
/// job self-resolve (roadmap step 6).
pub(crate) async fn claim(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
) -> AppResult<ClaimOutcome> {
    let max_replays = i32::try_from(state.lease.max_replays).unwrap_or(i32::MAX);
    let poisoned = sqlx::query_as!(
        SessionRow,
        r#"UPDATE agent_sessions
           SET status = 'failed', error_code = $3, error_message = $4, last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2 AND status = 'running'
             AND lease_owner IS NOT NULL AND lease_expires_at < now()
             AND replay_attempts >= $5
           RETURNING id, tenant_id, channel_id, thread_root_id, agent_id, parent_session_id, trace_id,
                     kind, status AS "status: SessionStatus", error_code, error_message,
                     pending_inputs AS "pending_inputs: Json<Transcript>",
                     transcript AS "transcript: Json<Transcript>",
                     system_prompt, last_activity_at, created_at, archived_at, execution_id"#,
        session_id,
        tenant_id,
        ErrorCode::ReplayExhausted.as_str(),
        REPLAY_EXHAUSTED,
        max_replays
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?;
    if let Some(row) = poisoned {
        let session = Session::from(row);
        tracing::warn!(
            %session_id,
            replays = state.lease.max_replays,
            "the replay bound is exhausted; the session is failed instead of relayed"
        );
        if let Err(error) = wake::log_finished(state, &session).await {
            tracing::error!(
                error = %error,
                %session_id,
                "could not log the finished session"
            );
        }
        broadcast(state, &session).await;
        return Ok(ClaimOutcome::Poisoned(session));
    }
    let row = sqlx::query_as!(
        SessionRow,
        r#"UPDATE agent_sessions
           SET status = 'running', error_code = NULL, error_message = NULL, last_activity_at = now(),
               execution_id = COALESCE(execution_id, uuidv7()),
               lease_owner = $3,
               lease_expires_at = now() + $4,
               replay_attempts = replay_attempts + CASE WHEN lease_owner IS NOT NULL THEN 1 ELSE 0 END
           WHERE id = $1 AND tenant_id = $2 AND status = 'running'
             AND (lease_owner IS NULL OR (lease_expires_at < now() AND replay_attempts < $5))
           RETURNING id, tenant_id, channel_id, thread_root_id, agent_id, parent_session_id, trace_id,
                     kind, status AS "status: SessionStatus", error_code, error_message,
                     pending_inputs AS "pending_inputs: Json<Transcript>",
                     transcript AS "transcript: Json<Transcript>",
                     system_prompt, last_activity_at, created_at, archived_at, execution_id"#,
        session_id,
        tenant_id,
        state.lease.owner,
        state.lease.ttl_interval(),
        max_replays
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(match row {
        Some(row) => ClaimOutcome::Claimed(row),
        None => ClaimOutcome::Refused,
    })
}

/// Closes an execution. Guarded by `running` and fenced by `execution_id` AND
/// `lease_owner`: a late finish from a dead worker can never overwrite a newer
/// execution, and — because a relay hands over the SAME `execution_id` (D5) —
/// the owner fence is what fences off the previous incarnation of a relayed
/// execution once the handover took the lease. A late `done` can never overwrite
/// a `cancelled` written by a stop. The lease columns are left for the next
/// claim to overwrite. A close that happens logs a `session/finished` event; a
/// logging failure is traced, never propagated: observability must not change
/// the outcome it observes.
pub(crate) async fn finish(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    execution_id: Uuid,
    status: SessionStatus,
    error: Option<(&str, String)>,
) -> AppResult<Option<Session>> {
    let (error_code, error_message) = match error {
        Some((code, message)) => (Some(code.to_string()), Some(message)),
        None => (None, None),
    };
    let row = sqlx::query_as!(
        SessionRow,
        r#"UPDATE agent_sessions
           SET status = $4, error_code = $5, error_message = $6, last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2 AND status = 'running' AND execution_id = $3
             AND lease_owner = $7
           RETURNING id, tenant_id, channel_id, thread_root_id, agent_id, parent_session_id, trace_id,
                     kind, status AS "status: SessionStatus", error_code, error_message,
                     pending_inputs AS "pending_inputs: Json<Transcript>",
                     transcript AS "transcript: Json<Transcript>",
                     system_prompt, last_activity_at, created_at, archived_at, execution_id"#,
        session_id,
        tenant_id,
        execution_id,
        status as SessionStatus,
        error_code,
        error_message,
        state.lease.owner
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?;
    let Some(session) = row.map(Session::from) else {
        return Ok(None);
    };
    if let Err(error) = wake::log_finished(state, &session).await {
        tracing::error!(
            error = %error,
            session_id = %session.id,
            "could not log the finished session"
        );
    }
    Ok(Some(session))
}

/// The instructions a session was born with: stored on its row before its first
/// execution, then read-only, so editing an agent never re-instructs a session
/// that already exists. A row created before the column existed gets them
/// written once, here, before anything is sent to the provider.
pub(crate) async fn instructions(
    state: &AppState,
    tenant_id: Uuid,
    session: &Session,
) -> AppResult<String> {
    if let Some(stored) = session.system_prompt.as_deref() {
        return Ok(stored.to_string());
    }
    let agent = sqlx::query!(
        r#"SELECT name, mission FROM agents WHERE id = $1 AND tenant_id = $2"#,
        session.agent_id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::AgentNotFound,
            404,
            format!("agent {} not found", session.agent_id),
        )
    })?;
    let text =
        shared::projection::frozen_instructions(session.agent_id, &agent.name, &agent.mission);
    sqlx::query!(
        r#"UPDATE agent_sessions SET system_prompt = $3
           WHERE id = $1 AND tenant_id = $2 AND system_prompt IS NULL"#,
        session.id,
        tenant_id,
        text
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(text)
}
