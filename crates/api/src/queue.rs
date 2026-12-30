//! The queue seam of the wake path (docs/architecture-execution.md, decision D1
//! and roadmap step 2).
//!
//! A wake — a mention or a note that revives or opens a session — is enqueued
//! through [`JobQueue`]. Two implementations exist:
//!
//! - [`InProcess`], the current path: a push into the channel the dispatcher
//!   task drains, which spawns the execution. It is the only one that executes
//!   today.
//! - [`Pgmq`], the durable queue of the target architecture: an INSERT into the
//!   pgmq schema, in the same Postgres transaction as the message write when the
//!   caller passes one. Nothing dequeues it yet.
//!
//! While `FACTORY_QUEUE_SHADOW=pgmq` is set, every wake goes to both: the
//! in-process push executes, the pgmq enqueue is best-effort and only traced, so
//! observability never changes behavior. The two paths are compared in the logs
//! until roadmap step 4 switches the execution over and deletes the in-process
//! one.

use std::future::Future;
use std::pin::Pin;

use sqlx::{PgPool, Postgres, Transaction};
use tokio::sync::mpsc;
use uuid::Uuid;

use shared::error::{AppError, AppResult};

use crate::sessions::StartRequest;

/// The pgmq queue every wake is enqueued to. It lives in the pgmq schema, outside
/// the business schema (decision D1); the extension and the queue are installed by
/// [`ensure_pgmq`].
pub const QUEUE: &str = "session_wake";

/// The payload of one wake job: who to wake, and which attempt of the execution
/// this is. The shape is what roadmap step 2 validates under real load; the
/// attempt counter stays 1 until roadmap step 6 introduces replays.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WakeJob {
    pub tenant_id: Uuid,
    pub session_id: Uuid,
    pub attempt: u32,
}

/// A queue a wake can be enqueued to.
///
/// `send` takes an optional transaction: when the caller is inside the Postgres
/// transaction that writes the message and the `pending_inputs` append, the
/// enqueue joins it, so a wake can never exist without its message and never the
/// reverse (decision D1). Without one, the enqueue runs on the queue's own
/// connection, after the commit — what the shadow mode does from `announce`.
pub trait JobQueue: Send + Sync {
    /// Enqueues one wake job. Implementations that cannot join a Postgres
    /// transaction ([`InProcess`]) refuse a `Some` transaction rather than
    /// silently ignoring it.
    fn send<'a, 'c: 'a>(
        &'a self,
        job: &'a WakeJob,
        tx: Option<&'a mut Transaction<'c, Postgres>>,
    ) -> Pin<Box<dyn Future<Output = AppResult<()>> + Send + 'a>>;
}

/// The current wake path: a push into the in-process channel the dispatcher task
/// drains ([`crate::sessions::dispatch_starts`]), which spawns the execution.
/// This is the implementation that executes; the durable one only observes until
/// roadmap step 4.
#[derive(Clone)]
pub struct InProcess {
    starts: mpsc::Sender<StartRequest>,
}

impl InProcess {
    /// Wraps the sending half of the dispatcher channel.
    #[must_use]
    pub fn new(starts: mpsc::Sender<StartRequest>) -> Self {
        Self { starts }
    }
}

impl JobQueue for InProcess {
    fn send<'a, 'c: 'a>(
        &'a self,
        job: &'a WakeJob,
        tx: Option<&'a mut Transaction<'c, Postgres>>,
    ) -> Pin<Box<dyn Future<Output = AppResult<()>> + Send + 'a>> {
        Box::pin(async move {
            if tx.is_some() {
                return Err(AppError::Internal(
                    "the in-process queue cannot join a database transaction".to_string(),
                ));
            }
            self.starts
                .send(StartRequest {
                    tenant_id: job.tenant_id,
                    session_id: job.session_id,
                })
                .await
                .map_err(|_| AppError::Internal("the start queue is closed".to_string()))
        })
    }
}

/// The durable queue of the target architecture: an enqueue through the pgmq
/// extension, in the caller's transaction when one is passed. Nothing dequeues
/// the jobs yet — roadmap step 4 grows the worker role that does.
#[derive(Clone)]
pub struct Pgmq {
    pool: PgPool,
}

impl Pgmq {
    /// Binds the queue to the pool it enqueues on.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl JobQueue for Pgmq {
    fn send<'a, 'c: 'a>(
        &'a self,
        job: &'a WakeJob,
        tx: Option<&'a mut Transaction<'c, Postgres>>,
    ) -> Pin<Box<dyn Future<Output = AppResult<()>> + Send + 'a>> {
        Box::pin(async move {
            let payload = serde_json::to_value(job).map_err(|error| {
                AppError::Internal(format!("a wake job is not serializable: {error}"))
            })?;
            let msg_id = match tx {
                Some(tx) => sqlx::query_scalar!(
                    r#"SELECT pgmq.send($1, $2::jsonb) AS "msg_id!""#,
                    QUEUE,
                    payload
                )
                .fetch_one(&mut **tx)
                .await
                .map_err(AppError::Database)?,
                None => sqlx::query_scalar!(
                    r#"SELECT pgmq.send($1, $2::jsonb) AS "msg_id!""#,
                    QUEUE,
                    payload
                )
                .fetch_one(&self.pool)
                .await
                .map_err(AppError::Database)?,
            };
            tracing::debug!(%msg_id, queue = QUEUE, session_id = %job.session_id, "wake job enqueued to pgmq");
            Ok(())
        })
    }
}

/// Installs the pgmq extension and creates the wake queue, idempotently
/// (`pgmq.create` skips the tables that already exist). Boot-time setup, run only
/// when shadow mode is on: a managed Postgres that refuses `CREATE EXTENSION`
/// must not prevent the API from starting — the caller treats a failure as
/// best-effort, and the shadow enqueues then fail, traced, without effect.
///
/// The whole setup runs in one transaction under an advisory lock: `CREATE
/// EXTENSION IF NOT EXISTS` alone races on the catalog unique index when two
/// replicas boot at once (or two test processes run in parallel), and the lock
/// makes the second waiter see the first one's committed extension.
pub async fn ensure_pgmq(pool: &PgPool) -> AppResult<()> {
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
    sqlx::query!("SELECT pgmq.create($1)", QUEUE)
        .execute(&mut *tx)
        .await
        .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)
}

/// The payloads the durable queue holds for one session, with their message ids.
/// Reads the queue table directly, so asserting never consumes a message's
/// visibility; the table name derives from [`QUEUE`]. Test-only: production code
/// never reads the queue, the worker role will (roadmap step 4).
#[cfg(test)]
pub(crate) async fn shadow_rows(pool: &PgPool, session_id: Uuid) -> Vec<(i64, serde_json::Value)> {
    use sqlx::Row;
    let sql =
        format!("SELECT msg_id, message FROM pgmq.q_{QUEUE} WHERE message->>'session_id' = $1");
    sqlx::query(&sql)
        .bind(session_id.to_string())
        .fetch_all(pool)
        .await
        .expect("the shadow queue rows")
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
pub(crate) async fn delete_shadow_rows(pool: &PgPool, session_id: Uuid) {
    for (msg_id, _) in shadow_rows(pool, session_id).await {
        sqlx::query("SELECT pgmq.delete($1, $2)")
            .bind(QUEUE)
            .bind(msg_id)
            .fetch_one(pool)
            .await
            .expect("a shadow row delete");
    }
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

    #[tokio::test]
    async fn in_process_pushes_the_start_request_to_the_dispatcher() {
        let (tx, mut rx) = mpsc::channel(1);
        let queue = InProcess::new(tx);
        let job = WakeJob {
            tenant_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            attempt: 1,
        };
        queue.send(&job, None).await.expect("a push");
        let request = rx.recv().await.expect("a start request");
        assert_eq!(request.tenant_id, job.tenant_id);
        assert_eq!(request.session_id, job.session_id);
    }

    #[tokio::test]
    async fn in_process_reports_a_closed_dispatcher_channel() {
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        let queue = InProcess::new(tx);
        let job = WakeJob {
            tenant_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            attempt: 1,
        };
        assert!(queue.send(&job, None).await.is_err());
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
        ensure_pgmq(&pool).await.expect("the pgmq queue");
        Some(pool)
    }

    #[tokio::test]
    async fn a_pgmq_send_joins_the_callers_transaction() {
        let Some(pool) = pool().await else {
            return;
        };
        let queue = Pgmq::new(pool.clone());
        let job = WakeJob {
            tenant_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            attempt: 1,
        };

        let mut tx = pool.begin().await.expect("a transaction");
        queue
            .send(&job, Some(&mut tx))
            .await
            .expect("a coupled enqueue");
        assert!(
            shadow_rows(&pool, job.session_id).await.is_empty(),
            "an uncommitted enqueue is invisible"
        );
        tx.rollback().await.expect("a rollback");
        assert!(
            shadow_rows(&pool, job.session_id).await.is_empty(),
            "a rolled back enqueue never happened"
        );

        let mut tx = pool.begin().await.expect("a transaction");
        queue
            .send(&job, Some(&mut tx))
            .await
            .expect("a coupled enqueue");
        tx.commit().await.expect("a commit");
        let rows = shadow_rows(&pool, job.session_id).await;
        assert_eq!(rows.len(), 1, "a committed enqueue is visible");
        assert_eq!(
            rows[0].1,
            serde_json::to_value(&job).expect("the payload"),
            "the payload shape survives the round trip"
        );
        delete_shadow_rows(&pool, job.session_id).await;
        assert!(
            shadow_rows(&pool, job.session_id).await.is_empty(),
            "the delete removed the row"
        );
    }

    #[tokio::test]
    async fn a_pgmq_send_without_a_transaction_runs_on_the_pool() {
        let Some(pool) = pool().await else {
            return;
        };
        let queue = Pgmq::new(pool.clone());
        let job = WakeJob {
            tenant_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            attempt: 1,
        };
        queue.send(&job, None).await.expect("an enqueue");
        let rows = shadow_rows(&pool, job.session_id).await;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1["attempt"], serde_json::json!(1));
        delete_shadow_rows(&pool, job.session_id).await;
    }
}
