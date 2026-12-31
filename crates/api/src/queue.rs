//! The durable wake queue (docs/architecture-execution.md, decision D1 and
//! roadmap step 4): [pgmq](https://github.com/pgmq/pgmq), in its own Postgres
//! schema outside the business schema, called through raw sqlx so every call is
//! verified at compile time against the pinned extension.
//!
//! A wake — a mention or a note that revives or opens a session — is enqueued
//! with [`enqueue`] in the **same transaction** as the message write, so a
//! committed message always has a durable wake and never the reverse. The
//! worker role ([`crate::worker`]) dequeues the jobs with [`read`], renews
//! their visibility with [`set_vt`] while the execution runs, and removes them
//! with [`delete`] when it is over. The queue name travels with the callers:
//! one name per deployment ([`QUEUE`]), and a per-fixture name in the tests so
//! parallel test processes never steal each other's jobs.

use std::time::Duration;

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use shared::error::{AppError, AppResult};

/// The pgmq queue every wake is enqueued to in a deployment. It lives in the
/// pgmq schema, outside the business schema (decision D1); the extension and
/// the queue are installed by [`ensure_pgmq`].
pub const QUEUE: &str = "session_wake";

/// The payload of one wake job: who to wake, and which attempt of the execution
/// this job carries. The original wake of an execution is attempt 1; a boot
/// re-enqueue (roadmap step 6) carries the replay it arms, `replay_attempts + 1`.
/// The counter is informational — the poison pill is enforced on the session
/// row at claim time, never from the payload — and logged at dequeue.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WakeJob {
    pub tenant_id: Uuid,
    pub session_id: Uuid,
    pub attempt: u32,
}

/// One dequeued job: the pgmq message id (what the visibility heartbeats and
/// the delete address) and the raw payload, parsed by the caller so an
/// unreadable payload can be deleted instead of poisoning the queue.
#[derive(Debug)]
pub struct Dequeued {
    pub msg_id: i64,
    pub message: serde_json::Value,
}

/// Enqueues one wake job inside the caller's transaction: the enqueue commits
/// or rolls back with the message write (decision D1).
pub async fn enqueue(
    tx: &mut Transaction<'_, Postgres>,
    queue: &str,
    job: &WakeJob,
) -> AppResult<()> {
    let payload = serde_json::to_value(job)
        .map_err(|error| AppError::Internal(format!("a wake job is not serializable: {error}")))?;
    let msg_id = sqlx::query_scalar!(
        r#"SELECT pgmq.send($1, $2::jsonb) AS "msg_id!""#,
        queue,
        payload
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::Database)?;
    tracing::debug!(%msg_id, queue, session_id = %job.session_id, "wake job enqueued");
    Ok(())
}

/// Reads one job, hiding it from the other workers for `vt` (the visibility
/// timeout, D5: 10–15 s). `None` means the queue is empty. A read job that is
/// neither deleted nor renewed becomes visible again when the timeout expires:
/// that redelivery is the replay mechanism.
pub async fn read(pool: &PgPool, queue: &str, vt: Duration) -> AppResult<Option<Dequeued>> {
    let vt_secs = i32::try_from(vt.as_secs()).unwrap_or(i32::MAX);
    let row = sqlx::query!(
        r#"SELECT msg_id AS "msg_id!", message AS "message!" FROM pgmq.read($1::text, $2::integer, 1)"#,
        queue,
        vt_secs
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)?;
    Ok(row.map(|row| Dequeued {
        msg_id: row.msg_id,
        message: row.message,
    }))
}

/// Renews the visibility of an in-flight job for `vt` from now. The worker
/// heartbeats this while its execution runs, so a long execution never becomes
/// visible to another worker mid-flight.
pub async fn set_vt(pool: &PgPool, queue: &str, msg_id: i64, vt: Duration) -> AppResult<()> {
    let vt_secs = i32::try_from(vt.as_secs()).unwrap_or(i32::MAX);
    sqlx::query!(
        r#"SELECT msg_id FROM pgmq.set_vt($1::text, $2::bigint, $3::integer)"#,
        queue,
        msg_id,
        vt_secs
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

/// Removes a job whose execution is over. A delete that fails is traced by the
/// caller: the redelivered job finds the session closed and deletes itself.
pub async fn delete(pool: &PgPool, queue: &str, msg_id: i64) -> AppResult<()> {
    sqlx::query_scalar!(
        r#"SELECT pgmq.delete($1::text, $2::bigint) AS "deleted!""#,
        queue,
        msg_id
    )
    .fetch_one(pool)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

/// Whether the queue still holds any job for a session, visible or in-flight.
/// Reads the queue table directly rather than `pgmq.read`: a read only sees
/// visible messages, and an in-flight job of a dead worker is exactly the job
/// a boot reconciliation must not duplicate (roadmap step 6). The table name
/// derives from the queue name, which is a deployment constant
/// ([`QUEUE`]) or a per-fixture test name — never user input — so the dynamic
/// SQL cannot be injected; pgmq exposes no function that lists a queue's
/// messages without consuming their visibility.
pub async fn has_job(
    conn: &mut sqlx::PgConnection,
    queue: &str,
    session_id: Uuid,
) -> AppResult<bool> {
    use sqlx::Row;
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM pgmq.q_{queue} WHERE message->>'session_id' = $1) AS \"exists\""
    );
    let row = sqlx::query(&sql)
        .bind(session_id.to_string())
        .fetch_one(conn)
        .await
        .map_err(AppError::Database)?;
    row.try_get::<bool, _>("exists").map_err(AppError::Database)
}

/// Installs the pgmq extension and creates the wake queue, idempotently
/// (`pgmq.create` skips the tables that already exist). Boot-time setup, run by
/// every role: without the queue no wake can be enqueued, so a failure here is
/// fatal at boot, not best-effort.
///
/// The whole setup runs in one transaction under an advisory lock: `CREATE
/// EXTENSION IF NOT EXISTS` alone races on the catalog unique index when two
/// replicas boot at once (or two test processes run in parallel), and the lock
/// makes the second waiter see the first one's committed extension.
pub async fn ensure_pgmq(pool: &PgPool, queue: &str) -> AppResult<()> {
    const SETUP_LOCK: i64 = i64::from_be_bytes(*b"factory-");
    let mut tx = pool.begin().await.map_err(AppError::Database)?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SETUP_LOCK)
        .execute(&mut *tx)
        .await
        .map_err(AppError::Database)?;
    sqlx::query("CREATE EXTENSION IF NOT EXISTS pgmq")
        .execute(&mut *tx)
        .await
        .map_err(AppError::Database)?;
    sqlx::query!("SELECT pgmq.create($1)", queue)
        .execute(&mut *tx)
        .await
        .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)
}

/// The payloads the queue holds for one session, with their message ids. Reads
/// the queue table directly, so asserting never consumes a message's
/// visibility; the table name derives from the queue name. Test-only.
#[cfg(test)]
pub(crate) async fn queue_rows(
    pool: &PgPool,
    queue: &str,
    session_id: Uuid,
) -> Vec<(i64, serde_json::Value)> {
    use sqlx::Row;
    let sql =
        format!("SELECT msg_id, message FROM pgmq.q_{queue} WHERE message->>'session_id' = $1");
    sqlx::query(&sql)
        .bind(session_id.to_string())
        .fetch_all(pool)
        .await
        .expect("the queue rows")
        .iter()
        .map(|row| {
            (
                row.get::<i64, _>("msg_id"),
                row.get::<serde_json::Value, _>("message"),
            )
        })
        .collect()
}

/// Removes the queue rows of one session through the pgmq API. Test-only
/// cleanup of the disposable test database.
#[cfg(test)]
pub(crate) async fn delete_queue_rows(pool: &PgPool, queue: &str, session_id: Uuid) {
    for (msg_id, _) in queue_rows(pool, queue, session_id).await {
        delete(pool, queue, msg_id)
            .await
            .expect("a queue row delete");
    }
}

/// The visibility deadline of one queued message, read from the queue table.
/// Test-only: asserting a release zeroed it never consumes the message.
#[cfg(test)]
pub(crate) async fn visibility_of(
    pool: &PgPool,
    queue: &str,
    msg_id: i64,
) -> chrono::DateTime<chrono::Utc> {
    use sqlx::Row;
    let sql = format!("SELECT vt FROM pgmq.q_{queue} WHERE msg_id = $1");
    let row = sqlx::query(&sql)
        .bind(msg_id)
        .fetch_one(pool)
        .await
        .expect("the queue row");
    row.get::<chrono::DateTime<chrono::Utc>, _>("vt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wake_job_payload_is_the_validated_shape() {
        let job = WakeJob {
            tenant_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            attempt: 1,
        };
        let payload = serde_json::to_value(&job).expect("a payload");
        assert_eq!(
            payload,
            serde_json::json!({
                "tenant_id": job.tenant_id,
                "session_id": job.session_id,
                "attempt": 1,
            })
        );
        let round_trip: WakeJob = serde_json::from_value(payload).expect("a wake job");
        assert_eq!(round_trip, job);
    }

    /// Nothing to run without a database: the CI has none, same gate as the
    /// session engine tests. The database must be disposable.
    async fn pool() -> Option<PgPool> {
        let url = std::env::var("FACTORY_TEST_DATABASE_URL").ok()?;
        let pool = PgPool::connect(&url).await.expect("the test database");
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("the migrations");
        Some(pool)
    }

    fn test_queue() -> String {
        format!("wake_q_{}", &Uuid::new_v4().simple().to_string()[..12])
    }

    #[tokio::test]
    async fn an_enqueue_joins_the_callers_transaction() {
        let Some(pool) = pool().await else {
            return;
        };
        let queue = test_queue();
        ensure_pgmq(&pool, &queue).await.expect("the pgmq queue");
        let job = WakeJob {
            tenant_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            attempt: 1,
        };

        let mut tx = pool.begin().await.expect("a transaction");
        enqueue(&mut tx, &queue, &job)
            .await
            .expect("a coupled enqueue");
        assert!(
            queue_rows(&pool, &queue, job.session_id).await.is_empty(),
            "an uncommitted enqueue is invisible"
        );
        tx.rollback().await.expect("a rollback");
        assert!(
            queue_rows(&pool, &queue, job.session_id).await.is_empty(),
            "a rolled back enqueue never happened"
        );

        let mut tx = pool.begin().await.expect("a transaction");
        enqueue(&mut tx, &queue, &job)
            .await
            .expect("a coupled enqueue");
        tx.commit().await.expect("a commit");
        let rows = queue_rows(&pool, &queue, job.session_id).await;
        assert_eq!(rows.len(), 1, "a committed enqueue is visible");
        assert_eq!(
            rows[0].1,
            serde_json::to_value(&job).expect("the payload"),
            "the payload shape survives the round trip"
        );

        let dequeued = read(&pool, &queue, Duration::from_secs(30))
            .await
            .expect("a read")
            .expect("the enqueued job is dequeued");
        assert_eq!(dequeued.msg_id, rows[0].0);
        let job_back: WakeJob = serde_json::from_value(dequeued.message).expect("a wake job");
        assert_eq!(job_back, job);
        assert!(
            read(&pool, &queue, Duration::from_secs(30))
                .await
                .expect("a read")
                .is_none(),
            "a dequeued job is invisible until its visibility timeout expires"
        );

        delete(&pool, &queue, dequeued.msg_id)
            .await
            .expect("a delete");
        assert!(
            queue_rows(&pool, &queue, job.session_id).await.is_empty(),
            "the delete removed the row"
        );
    }

    #[tokio::test]
    async fn a_set_vt_heartbeat_keeps_a_job_invisible() {
        let Some(pool) = pool().await else {
            return;
        };
        let queue = test_queue();
        ensure_pgmq(&pool, &queue).await.expect("the pgmq queue");
        let job = WakeJob {
            tenant_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            attempt: 1,
        };
        let mut tx = pool.begin().await.expect("a transaction");
        enqueue(&mut tx, &queue, &job).await.expect("an enqueue");
        tx.commit().await.expect("a commit");

        let first = read(&pool, &queue, Duration::from_secs(1))
            .await
            .expect("a read")
            .expect("the job");
        set_vt(&pool, &queue, first.msg_id, Duration::from_secs(60))
            .await
            .expect("a visibility renewal");
        tokio::time::sleep(Duration::from_millis(1100)).await;
        assert!(
            read(&pool, &queue, Duration::from_secs(1))
                .await
                .expect("a read")
                .is_none(),
            "the renewed visibility outlived the original one-second timeout"
        );
        delete_queue_rows(&pool, &queue, job.session_id).await;
    }
}
