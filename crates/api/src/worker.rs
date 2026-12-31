//! The worker role (docs/architecture-execution.md, D2 and roadmap step 4). Same
//! binary as the api role; `FACTORY_ROLE` selects which roles a process runs,
//! defaulting to both — the solo one-command deployment is unchanged.
//!
//! The loop dequeues wake jobs from the durable queue, claims the session (the
//! two-branch claim of [`crate::sessions`]: adopt an armed row, or hand over an
//! expired lease), runs the execution under the lease heartbeat and a visibility
//! heartbeat on the queue message, and deletes the job when the execution is
//! over. Each job runs in its own task so one long execution never blocks the
//! others, like the dispatcher of the in-process path spawned executions.
//!
//! A refused claim never deletes the job: a session running under another
//! worker's fresh lease keeps its job queued, and the visibility timeout
//! redelivers it until the lease expires and the claim hands over. A job that
//! finds its session closed (finished, cancelled, waiting for a person, gone)
//! is stale — its wake was already consumed — and is deleted, so a redelivered
//! job can never start a second execution.

use std::time::Duration;

use uuid::Uuid;

use shared::error::AppResult;
use shared::types::{Session, SessionStatus};

use crate::queue::{self, Dequeued, WakeJob};
use crate::routes::AppState;
use crate::sessions;

/// The tunable timings of the worker loop (D9: config constants, tuned from the
/// execution-duration logs, never hardcoded in the loop).
#[derive(Debug, Clone)]
pub struct WorkerConfig {
    /// The visibility timeout of a dequeued job: how long a read hides the
    /// message from the other workers. Default 15 s (D5: 10–15 s).
    pub visibility_timeout: Duration,
    /// How often the visibility of an in-flight job is renewed while its
    /// execution runs. Default 5 s (D5: every ~5 s), well inside the timeout.
    pub visibility_heartbeat: Duration,
    /// How long the loop waits before polling an empty queue again.
    pub poll: Duration,
}

impl WorkerConfig {
    /// The timings of this process, read from the environment like the other
    /// single-underscore `FACTORY_*` flags: `FACTORY_WORKER_VT_SECS`,
    /// `FACTORY_WORKER_VT_HEARTBEAT_SECS` and `FACTORY_WORKER_POLL_MS`. An
    /// unreadable or non-positive value falls back to the default with a
    /// warning, never to a panic: a bad tuning must not prevent boot.
    pub fn from_env() -> Self {
        Self {
            visibility_timeout: Duration::from_secs(env_positive("FACTORY_WORKER_VT_SECS", 15)),
            visibility_heartbeat: Duration::from_secs(env_positive(
                "FACTORY_WORKER_VT_HEARTBEAT_SECS",
                5,
            )),
            poll: Duration::from_millis(env_positive("FACTORY_WORKER_POLL_MS", 200)),
        }
    }
}

fn env_positive(var: &str, default: u64) -> u64 {
    match std::env::var(var) {
        Ok(value) => match value.parse::<u64>() {
            Ok(parsed) if parsed > 0 => parsed,
            _ => {
                tracing::warn!(value = %value, %var, default, "invalid worker timing; using the default");
                default
            }
        },
        Err(_) => default,
    }
}

/// The worker loop: poll the queue and run every dequeued job in its own task.
/// Runs until the process is stopped; the graceful shutdown that releases held
/// leases on SIGTERM (D6) arrives with the replay semantics of roadmap step 6.
pub async fn run(state: AppState, config: WorkerConfig) -> AppResult<()> {
    loop {
        match queue::read(&state.pool, &state.queue, config.visibility_timeout).await {
            Ok(Some(dequeued)) => {
                let state = state.clone();
                let config = config.clone();
                tokio::spawn(async move {
                    process(&state, &config, dequeued).await;
                });
            }
            Ok(None) => tokio::time::sleep(config.poll).await,
            Err(error) => {
                tracing::error!(error = %error, "the queue read failed; retrying");
                tokio::time::sleep(config.poll).await;
            }
        }
    }
}

/// One dequeued job: parse it, log the dequeue, claim the session, and either
/// run the execution or leave/delete the job (see the module doc).
async fn process(state: &AppState, config: &WorkerConfig, dequeued: Dequeued) {
    let Dequeued { msg_id, message } = dequeued;
    let job: WakeJob = match serde_json::from_value(message) {
        Ok(job) => job,
        Err(error) => {
            tracing::error!(
                error = %error,
                %msg_id,
                "a queued message is not a wake job; it is deleted"
            );
            delete(state, msg_id).await;
            return;
        }
    };
    if let Err(error) = sessions::log_event_of(
        state,
        job.tenant_id,
        job.session_id,
        "session",
        "dequeued",
        serde_json::json!({ "attempt": job.attempt }),
    )
    .await
    {
        tracing::error!(error = %error, session_id = %job.session_id, "could not log the dequeued wake");
    }
    let row = match sessions::claim(state, job.tenant_id, job.session_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            refused(state, msg_id, &job).await;
            return;
        }
        Err(error) => {
            tracing::error!(
                error = %error,
                session_id = %job.session_id,
                "the claim failed; the job stays queued for the visibility timeout to retry"
            );
            return;
        }
    };
    let Some(execution_id) = row.execution_id else {
        tracing::error!(
            session_id = %job.session_id,
            "a claimed session carries no execution id; the job is deleted"
        );
        delete(state, msg_id).await;
        return;
    };
    let session = Session::from(row);
    let heartbeat = spawn_visibility_heartbeat(state, config, msg_id);
    let result = execute_claimed(state, &session, execution_id).await;
    heartbeat.abort();
    if let Err(error) = result {
        tracing::error!(
            error = %error,
            session_id = %job.session_id,
            "the execution could not start; the session is failed"
        );
        let code = error.code().to_string();
        let message = error.to_string();
        if let Err(error) = sessions::finish(
            state,
            job.tenant_id,
            job.session_id,
            execution_id,
            SessionStatus::Failed,
            Some((&code, message)),
        )
        .await
        {
            tracing::error!(error = %error, session_id = %job.session_id, "could not fail the session whose execution did not start");
        }
    }
    delete(state, msg_id).await;
}

/// A refused claim. A session still `running` holds a fresh lease owned by
/// another worker: the job stays queued and the visibility timeout redelivers
/// it until the claim hands over. Any other status — or a missing row — means
/// the wake was already consumed (finished, cancelled, waiting for a person):
/// the job is stale and is deleted, so it can never start a second execution.
async fn refused(state: &AppState, msg_id: i64, job: &WakeJob) {
    let status = sqlx::query!(
        r#"SELECT status AS "status: SessionStatus" FROM agent_sessions
           WHERE id = $1 AND tenant_id = $2"#,
        job.session_id,
        job.tenant_id
    )
    .fetch_optional(&state.pool)
    .await;
    match status {
        Ok(Some(row)) if row.status == SessionStatus::Running => {
            tracing::debug!(
                session_id = %job.session_id,
                %msg_id,
                "the session runs under another worker's fresh lease; the job stays queued"
            );
        }
        Ok(_) => delete(state, msg_id).await,
        Err(error) => {
            tracing::error!(
                error = %error,
                session_id = %job.session_id,
                "could not read the session of a refused claim; the job stays queued"
            );
        }
    }
}

/// Runs one claimed execution: the `session/started` event and the room
/// broadcast, then the execution itself, which closes the session (fenced
/// finish) before it returns. Crate-visible so the engine tests can drive the
/// same steps without a queue.
pub(crate) async fn execute_claimed(
    state: &AppState,
    session: &Session,
    execution_id: Uuid,
) -> AppResult<()> {
    announce_started(state, session).await?;
    sessions::execute_session(state.clone(), session.tenant_id, session.id, execution_id).await;
    Ok(())
}

/// The start of an execution: the instructions are stored on the row if they
/// were never written, the room is told, and the `session/started` event is
/// logged — after the `session/queued` of the wake and the `session/dequeued`
/// of the worker, so the database timestamps order the lifecycle (D9).
pub(crate) async fn announce_started(state: &AppState, session: &Session) -> AppResult<()> {
    let instructions = sessions::instructions(state, session.tenant_id, session).await?;
    sessions::broadcast(state, session).await;
    sessions::log_event(
        state,
        session,
        "session",
        "started",
        serde_json::json!({
            "agent_id": session.agent_id,
            "system_prompt_hash": shared::projection::instructions_fingerprint(&instructions),
        }),
    )
    .await
}

/// The visibility heartbeat of one in-flight job: renews the message's
/// visibility every `config.visibility_heartbeat` for the whole execution, so a
/// long open provider stream never becomes visible to another worker mid-flight.
/// Returns the task handle; the caller aborts it when the execution ends.
fn spawn_visibility_heartbeat(
    state: &AppState,
    config: &WorkerConfig,
    msg_id: i64,
) -> tokio::task::JoinHandle<()> {
    let pool = state.pool.clone();
    let queue_name = state.queue.clone();
    let every = config.visibility_heartbeat;
    let vt = config.visibility_timeout;
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(every);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            if let Err(error) = queue::set_vt(&pool, &queue_name, msg_id, vt).await {
                tracing::warn!(error = %error, %msg_id, "the visibility heartbeat failed");
            }
        }
    })
}

/// Deletes a consumed job. A failure is traced, never propagated: the
/// redelivered job finds the session closed and deletes itself.
async fn delete(state: &AppState, msg_id: i64) {
    if let Err(error) = queue::delete(&state.pool, &state.queue, msg_id).await {
        tracing::error!(error = %error, %msg_id, "could not delete the dequeued job; its redelivery will delete itself");
    }
}
