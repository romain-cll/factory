//! Restart reconciliation (docs/architecture-execution.md, D6, roadmap step 6).
//! A `running` row whose lease is **fresh** is left untouched: a live worker
//! holds it, and its queued job redelivers until the claim hands the execution
//! over once the lease expires. A `running` row whose lease is **expired or
//! absent** is orphaned — no heartbeat renews it — and is **replayed**: boot
//! re-enqueues its wake job so a worker relays the execution through the claim
//! handover, instead of failing it (`failed(interrupted)` was the pre-step-6
//! behavior). The re-enqueue is **existence-checked**: when the queue still
//! holds a job for the session — visible or in-flight — boot leaves the row
//! alone, because that job's redelivery is the replay. When no job exists (the
//! queue lost it), boot enqueues one. A duplicate is nevertheless harmless if
//! one ever slips through: the claim refuses a fresh-lease row and the worker
//! deletes a job that finds an idle row, so duplicates self-resolve.
//! `waiting_user` survives untouched: its pending call is in the transcript, so
//! the question is shown again and the answer resumes the session.

use sqlx::PgPool;
use uuid::Uuid;

use shared::error::{AppError, AppResult};

use crate::queue::{self, WakeJob};

/// Replays every orphaned execution the restart found. Returns how many rows
/// were re-enqueued. The boot sweeps every workspace (None); a test scopes the
/// sweep to its own workspace, because it shares the database with other tests
/// running in parallel and must not touch their sessions. Fresh leases and rows
/// whose job still exists are left for their workers (see the module doc).
pub async fn reconcile(pool: &PgPool, queue: &str, tenant_id: Option<Uuid>) -> AppResult<usize> {
    let rows = sqlx::query!(
        r#"SELECT id FROM agent_sessions
           WHERE status = 'running'
             AND (lease_expires_at IS NULL OR lease_expires_at < now())
             AND ($1::uuid IS NULL OR tenant_id = $1)"#,
        tenant_id
    )
    .fetch_all(pool)
    .await
    .map_err(AppError::Database)?;

    let mut reenqueued = 0;
    for row in rows {
        if reenqueue(pool, queue, row.id).await? {
            reenqueued += 1;
        }
    }
    Ok(reenqueued)
}

/// Re-enqueues the wake of one orphaned row, when its job is gone from the
/// queue. Runs in one transaction under the row lock: the re-check and the
/// existence check cannot race a concurrent claim (which takes the same lock),
/// and the enqueue commits or rolls back with the `session/recovering` event.
/// Returns whether a job was enqueued.
async fn reenqueue(pool: &PgPool, queue: &str, session_id: Uuid) -> AppResult<bool> {
    let mut tx = pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT tenant_id, replay_attempts FROM agent_sessions
           WHERE id = $1 AND status = 'running'
             AND (lease_expires_at IS NULL OR lease_expires_at < now())
           FOR UPDATE"#,
        session_id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    let Some(row) = row else {
        tx.rollback().await.map_err(AppError::Database)?;
        return Ok(false);
    };
    if queue::has_job(&mut tx, queue, session_id).await? {
        tx.rollback().await.map_err(AppError::Database)?;
        return Ok(false);
    }
    let attempt = u32::try_from(row.replay_attempts).unwrap_or(0) + 1;
    queue::enqueue(
        &mut tx,
        queue,
        &WakeJob {
            tenant_id: row.tenant_id,
            session_id,
            attempt,
        },
    )
    .await?;
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, session_id, trace_id, actor_agent_id, category, type, data)
           SELECT tenant_id, channel_id, id, trace_id, agent_id, 'session', 'recovering', $3
           FROM agent_sessions
           WHERE tenant_id = $1 AND id = $2"#,
        row.tenant_id,
        session_id,
        serde_json::json!({ "attempt": attempt })
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;
    Ok(true)
}
