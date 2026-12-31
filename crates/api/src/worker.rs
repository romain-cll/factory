//! The worker role (docs/architecture-execution.md, D2 and roadmap steps 4-6).
//! Same binary as the api role; `FACTORY_ROLE` selects which roles a process
//! runs, defaulting to both — the solo one-command deployment is unchanged.
//!
//! The loop dequeues wake jobs from the durable queue, claims the session (the
//! claim of [`crate::sessions`]: adopt an armed row, hand over an expired lease,
//! refuse a fresh one, fail a poisoned one), runs the execution under the lease
//! heartbeat and a visibility heartbeat on the queue message, and deletes the
//! job when the execution is over. Each job runs in its own task so one long
//! execution never blocks the others, like the dispatcher of the in-process path
//! spawned executions.
//!
//! A refused claim never deletes the job: a session running under another
//! worker's fresh lease keeps its job queued, and the visibility timeout
//! redelivers it until the lease expires and the claim hands over. A job that
//! finds its session closed (finished, cancelled, waiting for a person, gone)
//! is stale — its wake was already consumed — and is deleted, so a redelivered
//! job can never start a second execution. This is also what makes a duplicated
//! job self-resolve (roadmap step 6).
//!
//! **Graceful shutdown (D6, roadmap step 6)**: on SIGTERM or `ctrl_c` the loop
//! stops dequeuing, then releases every lease this process holds —
//! `lease_expires_at = now()` on the row and `set_vt = 0` on the held message —
//! and signals each held execution through the aborts registry, so it stops at
//! its next stream boundary without writing an outcome. A deploy therefore hands
//! the in-flight executions over to the next process almost instantly instead of
//! waiting out the lease TTL: the redelivered job claims the expired lease and
//! relays the execution. The interrupted execution's late `finish` is fenced (by
//! `execution_id` and `lease_owner`), and its job is kept queued — deleted only
//! once its session is closed — so the relay is never stranded. A deploy is a
//! brief interruption plus an automatic relay, never a user-visible failure.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use uuid::Uuid;

use shared::error::AppResult;
use shared::types::{Session, SessionStatus};

use crate::queue::{self, Dequeued, WakeJob};
use crate::routes::AppState;
use crate::sessions::{self, ClaimOutcome};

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

/// One lease this process holds: the execution it is running and the queue
/// message that wake arrived on — everything the graceful shutdown releases.
#[derive(Debug, Clone, Copy)]
struct HeldLease {
    tenant: Uuid,
    execution: Uuid,
    msg: i64,
}

/// The leases this process currently holds, keyed by session (one execution per
/// session at a time, so one entry per session). Fed by the job tasks, read by
/// the shutdown path; the lock is only ever held for a map operation.
#[derive(Clone, Default)]
pub(crate) struct HeldLeases(Arc<Mutex<HashMap<Uuid, HeldLease>>>);

impl HeldLeases {
    fn insert(&self, session_id: Uuid, lease: HeldLease) {
        let mut held = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        held.insert(session_id, lease);
    }

    fn remove(&self, session_id: Uuid) {
        let mut held = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        held.remove(&session_id);
    }

    fn snapshot(&self) -> Vec<(Uuid, HeldLease)> {
        let held = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        held.iter().map(|(id, lease)| (*id, *lease)).collect()
    }
}

/// The worker loop: poll the queue and run every dequeued job in its own task,
/// until the process is asked to stop ([`shutdown_signal`]).
pub async fn run(state: AppState, config: WorkerConfig) -> AppResult<()> {
    run_until(state, config, shutdown_signal()).await
}

/// The loop behind [`run`], with the shutdown signal as a parameter so a test
/// can trigger it deterministically instead of signaling the whole process.
pub(crate) async fn run_until(
    state: AppState,
    config: WorkerConfig,
    shutdown: impl std::future::Future<Output = ()>,
) -> AppResult<()> {
    let held = HeldLeases::default();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            () = &mut shutdown => break,
            dequeued = queue::read(&state.pool, &state.queue, config.visibility_timeout) => {
                match dequeued {
                    Ok(Some(dequeued)) => {
                        let state = state.clone();
                        let config = config.clone();
                        let held = held.clone();
                        tokio::spawn(async move {
                            process(&state, &config, dequeued, held).await;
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
    }
    let released = release_held(&state, &held).await;
    tracing::info!(
        released,
        "shutdown: the held leases are released for handover"
    );
    Ok(())
}

/// Waits for the signal that asks the process to stop: `ctrl_c` everywhere,
/// SIGTERM on unix. Both streams are created once per call; every listener of
/// the same signal fires, so the api role's serve loop and the worker loop can
/// each wait on their own.
async fn shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    let terminate = wait_for_sigterm();
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        result = ctrl_c => {
            if let Err(error) = result {
                tracing::error!(error = %error, "the ctrl_c listener failed");
            }
        }
        () = terminate => {}
    }
}

#[cfg(unix)]
async fn wait_for_sigterm() {
    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        Ok(mut stream) => {
            stream.recv().await;
        }
        Err(error) => {
            tracing::error!(error = %error, "the SIGTERM listener could not be installed");
            std::future::pending::<()>().await;
        }
    }
}

/// Releases every lease this process holds (D6): `lease_expires_at = now()` on
/// the row, fenced by `execution_id` and `lease_owner` so only what this process
/// still holds is released, and `set_vt = 0` on the held message so the queue
/// redelivers it immediately. Each held execution is also signalled through the
/// aborts registry, so it stops at its next stream boundary without writing an
/// outcome — the relay resumes it. Returns how many leases were released.
/// Failures are traced, never propagated: a lease that is not released expires
/// at its TTL and hands over anyway, just slower.
pub(crate) async fn release_held(state: &AppState, held: &HeldLeases) -> usize {
    let mut released = 0;
    for (session_id, lease) in held.snapshot() {
        if release_lease(state, session_id, lease.tenant, lease.execution, lease.msg).await {
            released += 1;
        }
        state.aborts.signal(session_id);
    }
    released
}

/// Releases one held lease: zeroes the row's lease deadline and the message's
/// visibility timeout. The next claim finds an expired lease and hands the
/// execution over; the redelivered job finds it immediately. Crate-visible so a
/// test can drive the release without running the whole loop.
pub(crate) async fn release_lease(
    state: &AppState,
    session_id: Uuid,
    tenant_id: Uuid,
    execution_id: Uuid,
    msg_id: i64,
) -> bool {
    let result = sqlx::query!(
        r#"UPDATE agent_sessions SET lease_expires_at = now()
           WHERE id = $1 AND tenant_id = $2 AND execution_id = $3 AND lease_owner = $4"#,
        session_id,
        tenant_id,
        execution_id,
        state.lease.owner
    )
    .execute(&state.pool)
    .await;
    let released = match result {
        Ok(result) => result.rows_affected() > 0,
        Err(error) => {
            tracing::error!(error = %error, %session_id, "could not release a held lease");
            false
        }
    };
    if let Err(error) = queue::set_vt(&state.pool, &state.queue, msg_id, Duration::ZERO).await {
        tracing::warn!(
            error = %error,
            %msg_id,
            "could not zero the visibility of a released job"
        );
    }
    released
}

/// One dequeued job: parse it, log the dequeue, claim the session, and either
/// run the execution or leave/delete the job (see the module doc).
async fn process(state: &AppState, config: &WorkerConfig, dequeued: Dequeued, held: HeldLeases) {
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
        Ok(ClaimOutcome::Claimed(row)) => row,
        Ok(ClaimOutcome::Refused) => {
            refused(state, msg_id, &job).await;
            return;
        }
        Ok(ClaimOutcome::Poisoned(session)) => {
            tracing::warn!(
                session_id = %session.id,
                code = session.error_code.as_deref().unwrap_or("unknown"),
                "the replay bound is exhausted; the session is failed and the job is consumed"
            );
            delete(state, msg_id).await;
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
    held.insert(
        job.session_id,
        HeldLease {
            tenant: job.tenant_id,
            execution: execution_id,
            msg: msg_id,
        },
    );
    let session = Session::from(row);
    let heartbeat = spawn_visibility_heartbeat(state, config, msg_id);
    let result = execute_claimed(state, &session, execution_id).await;
    heartbeat.abort();
    held.remove(job.session_id);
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
    delete_if_closed(state, msg_id, &job).await;
}

/// Deletes a consumed job only when its session is closed. An execution
/// interrupted by the graceful shutdown leaves the session `running`: its job
/// stays queued — its visibility was zeroed at the release — so the redelivery
/// relays it instead of stranding it. A job whose session closed (finished,
/// cancelled, waiting for a person, gone) is stale and is deleted, so it can
/// never start a second execution.
async fn delete_if_closed(state: &AppState, msg_id: i64, job: &WakeJob) {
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
                "the execution was interrupted; the job stays queued for the relay"
            );
        }
        Ok(_) => delete(state, msg_id).await,
        Err(error) => {
            tracing::error!(
                error = %error,
                session_id = %job.session_id,
                "could not read the session of a finished job; the job stays queued and its redelivery will delete itself"
            );
        }
    }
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
