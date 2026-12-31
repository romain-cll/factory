//! Stopping an execution, immediately: the row says `cancelled` and a Postgres
//! NOTIFY carries the `session_id` to the worker holding the execution, whose
//! LISTEN loop aborts the open provider stream — closing the stream is how a
//! provider learns that generation stops. The write and the notify commit
//! together, so a committed stop always wakes its worker, on any host
//! (docs/architecture-execution.md, D8). A worker that misses the notify still
//! stops at its next tool boundary: the `cancelled` status is guarded and
//! authoritative, so a missed notify costs latency, not correctness.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use sqlx::types::Json;

use super::document;
use tokio::sync::oneshot;
use uuid::Uuid;

use shared::error::{AppError, AppResult};
use shared::transcript::Transcript;
use shared::types::{Session, SessionStatus};

use super::{broadcast, load};
use crate::routes::AppState;

/// The executions this process is running, and the signal that aborts each.
/// Fed exclusively by the worker's LISTEN loop ([`crate::notify`]): the HTTP
/// stop never touches process memory — it writes the row and sends a NOTIFY,
/// and the loop delivers the signal here, so solo and split deployments
/// behave identically. An execution registers when it starts and clears when
/// it ends; a notify for a session this process does not run is ignored
/// (another worker holds it, or nobody does).
#[derive(Clone, Default)]
pub struct Aborts(Arc<Mutex<HashMap<Uuid, oneshot::Sender<()>>>>);

impl Aborts {
    /// Registers the signal of an execution that is about to start.
    pub fn register(&self, session_id: Uuid) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        let mut stops = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        stops.insert(session_id, sender);
        receiver
    }

    /// Aborts the execution of a session, if this process is running one.
    /// Called by the worker's LISTEN loop on a stop notification.
    pub fn signal(&self, session_id: Uuid) -> bool {
        let mut stops = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match stops.remove(&session_id) {
            Some(sender) => sender.send(()).is_ok(),
            None => false,
        }
    }

    /// Forgets a finished execution.
    pub fn clear(&self, session_id: Uuid) {
        let mut stops = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        stops.remove(&session_id);
    }
}

/// Writes `cancelled` and sends the worker holding the execution a NOTIFY,
/// then closes what the session was waiting for. The status comes first so
/// the execution that wakes up on the notification already finds the session
/// stopped. A stop that cancels a session logs a `session/finished` event; a
/// logging failure is traced, never propagated.
///
/// A stop deliberately bypasses the execution fence: it is the user's
/// authoritative override, and it must cancel whatever execution holds the session
/// — including one whose worker is dead. The fence protects the worker-authored
/// `finish` instead: the stopped execution's own finish matches neither the
/// `running` guard nor, once a new execution has been armed (a mention rotates
/// `execution_id`), the `execution_id` guard. The lease columns are left as they
/// are: the next claim or wake overwrites them, and the reconciliation only reads
/// `running` rows.
pub async fn stop(state: &AppState, tenant_id: Uuid, session_id: Uuid) -> AppResult<Session> {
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
            shared::error::ErrorCode::SessionNotFound,
            404,
            format!("session {session_id} not found"),
        )
    })?;

    let in_flight = matches!(
        row.status,
        SessionStatus::Running | SessionStatus::WaitingUser
    );
    if in_flight {
        let mut transcript = row.transcript.0;
        transcript.close_unanswered("cancelled", Utc::now());
        transcript
            .validate()
            .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
        sqlx::query!(
            r#"UPDATE agent_sessions
               SET status = 'cancelled', error_code = NULL, error_message = NULL,
                   transcript = $3, last_activity_at = now()
               WHERE id = $1 AND tenant_id = $2"#,
            session_id,
            tenant_id,
            document(&transcript)?
        )
        .execute(&mut *tx)
        .await
        .map_err(AppError::Database)?;
        crate::notify::send_stop(&mut tx, session_id).await?;
    }
    tx.commit().await.map_err(AppError::Database)?;

    let session = load(state, tenant_id, session_id).await?;
    if in_flight {
        if let Err(error) = super::wake::log_finished(state, &session).await {
            tracing::error!(
                error = %error,
                %session_id,
                "could not log the finished session"
            );
        }
    }
    broadcast(state, &session).await;
    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_signal_reaches_the_execution_that_registered_first() {
        let aborts = Aborts::default();
        let session_id = Uuid::new_v4();
        let mut receiver = aborts.register(session_id);
        assert!(aborts.signal(session_id), "the execution is listening");
        assert!(receiver.try_recv().is_ok(), "the signal arrived");
        assert!(!aborts.signal(session_id), "one signal per registration");
    }

    #[tokio::test]
    async fn a_cleared_execution_is_no_longer_listening() {
        let aborts = Aborts::default();
        let session_id = Uuid::new_v4();
        let _receiver = aborts.register(session_id);
        aborts.clear(session_id);
        assert!(!aborts.signal(session_id));
    }
}
