//! The execution lease (docs/architecture-execution.md, decision D5): every
//! execution holds a lease on its session row — an owner (the worker instance)
//! and a deadline — and renews the deadline for its whole life, provider
//! streaming included, so a `running` row whose lease lapses is provably
//! orphaned and can be handed over, while one with a fresh lease is owned.
//!
//! Still N=1 (roadmap step 3): one process holds every lease, so the lease is
//! exercised but never contended. The timing constants are tunable, not
//! hardcoded: they will be tuned from the execution-duration logs of roadmap
//! step 1 (decision D9).

use sqlx::postgres::types::PgInterval;
use uuid::Uuid;

use crate::routes::AppState;

/// The default lease deadline: 30 s after the last heartbeat (D5).
const DEFAULT_TTL: chrono::Duration = chrono::Duration::seconds(30);

/// The default heartbeat period: the lease is renewed every 5 s, well inside
/// its 30 s TTL (D5: every 5–10 s).
const DEFAULT_HEARTBEAT: chrono::Duration = chrono::Duration::seconds(5);

/// The default TTL as a SQL interval, the fallback of `ttl_interval`.
const DEFAULT_TTL_INTERVAL: PgInterval = PgInterval {
    months: 0,
    days: 0,
    microseconds: 30_000_000,
};

/// The default poison-pill bound: the most replays (claim-time handovers of an
/// expired lease) one execution survives before the session is failed (D6).
const DEFAULT_MAX_REPLAYS: u32 = 3;

/// The lease of one process: the worker instance id generated at boot, and the
/// tunable constants every claim, adoption and heartbeat of this process uses.
/// The durations are `chrono` ones so they bind straight to the SQL `interval`
/// parameters, without a numeric cast anywhere.
#[derive(Debug, Clone, Copy)]
pub struct Lease {
    /// The worker instance holding the leases this process takes. Generated at
    /// boot, so two processes never share an owner id.
    pub owner: Uuid,
    /// How long a claim or heartbeat extends the lease for.
    pub ttl: chrono::Duration,
    /// How often the heartbeat renews the lease during an execution.
    pub heartbeat: chrono::Duration,
    /// The poison pill (D6): the most handovers of an expired lease one
    /// execution survives. The handover that would exceed it fails the session
    /// with `session.replay_exhausted` instead of relaying it.
    pub max_replays: u32,
}

impl Lease {
    /// The lease of this process, read from the environment like the other
    /// single-underscore `FACTORY_*` flags (the config crate only collects the
    /// double-underscore ones): `FACTORY_LEASE_TTL_SECS`,
    /// `FACTORY_LEASE_HEARTBEAT_SECS` and `FACTORY_MAX_REPLAYS`, defaulting to
    /// the D5/D6 starting points. An unreadable or non-positive value falls
    /// back to the default with a warning, never to a panic: a bad tuning must
    /// not prevent the API from starting.
    pub fn from_env() -> Self {
        Self {
            owner: Uuid::new_v4(),
            ttl: env_secs("FACTORY_LEASE_TTL_SECS", DEFAULT_TTL),
            heartbeat: env_secs("FACTORY_LEASE_HEARTBEAT_SECS", DEFAULT_HEARTBEAT),
            max_replays: env_count("FACTORY_MAX_REPLAYS", DEFAULT_MAX_REPLAYS),
        }
    }

    /// The TTL as a SQL `interval` parameter, so every deadline is computed by
    /// the database clock (`now() + $ttl`) and never by the app clock: at N
    /// workers the lease is compared against `now()` on every host, and clock
    /// skew must not shrink or grow it. A whole-second TTL always converts; an
    /// unrepresentable one is a programming error, traced and replaced by the
    /// default rather than panicking the claim that hit it.
    pub fn ttl_interval(&self) -> PgInterval {
        PgInterval::try_from(self.ttl).unwrap_or_else(|error| {
            tracing::error!(
                error = %error,
                ttl = %self.ttl,
                "the lease TTL cannot be represented as a Postgres interval; using the default"
            );
            DEFAULT_TTL_INTERVAL
        })
    }
}

fn env_secs(var: &str, default: chrono::Duration) -> chrono::Duration {
    match std::env::var(var) {
        Ok(value) => match value.parse::<i64>() {
            Ok(secs) if secs > 0 => chrono::Duration::seconds(secs),
            _ => {
                tracing::warn!(value = %value, %var, default = %default, "invalid lease timing; using the default");
                default
            }
        },
        Err(_) => default,
    }
}

fn env_count(var: &str, default: u32) -> u32 {
    match std::env::var(var) {
        Ok(value) => match value.parse::<u32>() {
            Ok(parsed) if parsed > 0 => parsed,
            _ => {
                tracing::warn!(value = %value, %var, default, "invalid replay bound; using the default");
                default
            }
        },
        Err(_) => default,
    }
}

/// Spawns the heartbeat of one execution: a background task that renews
/// `lease_expires_at` every `lease.heartbeat` for the whole life of the
/// execution, provider streaming included — a long open stream never lets the
/// lease lapse, because the renewal does not wait for the stream.
///
/// The renewal is fenced by `execution_id` and `lease_owner`: the heartbeat of
/// a dead worker can never extend a lease that was handed over to another
/// worker. A renewal that touches no row means the lease was lost (handed over
/// or row gone): the task warns and stops, and the fenced `finish` makes sure
/// the execution can no longer write an outcome anyway. A database error is
/// traced and the task keeps trying: one failed beat must not kill the lease.
///
/// Returns the task handle; the caller aborts it when the execution ends.
pub(crate) fn spawn_heartbeat(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    execution_id: Uuid,
) -> tokio::task::JoinHandle<()> {
    let state = state.clone();
    let lease = state.lease;
    tokio::spawn(async move {
        let every = lease
            .heartbeat
            .to_std()
            .unwrap_or(std::time::Duration::from_secs(5));
        let mut ticker = tokio::time::interval(every);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let renewed = sqlx::query!(
                r#"UPDATE agent_sessions
                   SET lease_expires_at = now() + $5
                   WHERE id = $1 AND tenant_id = $2 AND execution_id = $3 AND lease_owner = $4"#,
                session_id,
                tenant_id,
                execution_id,
                lease.owner,
                lease.ttl_interval()
            )
            .execute(&state.pool)
            .await;
            match renewed {
                Ok(result) if result.rows_affected() > 0 => {}
                Ok(_) => {
                    tracing::warn!(
                        %session_id,
                        %execution_id,
                        "the execution lease was lost; the heartbeat stops"
                    );
                    break;
                }
                Err(error) => {
                    tracing::error!(error = %error, %session_id, "the lease heartbeat failed");
                }
            }
        }
    })
}
