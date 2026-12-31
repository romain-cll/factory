//! Stopping an execution, immediately: the row says `cancelled` and an in-memory
//! signal aborts the open provider stream, because closing the stream is how a
//! provider learns that generation stops. A database row wakes nobody, so the
//! registry is the only way to reach a task awaiting a stream.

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

/// Sessions whose execution is in flight, and the signal that aborts it.
#[derive(Clone, Default)]
pub struct Stops(Arc<Mutex<HashMap<Uuid, oneshot::Sender<()>>>>);

impl Stops {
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

    /// Aborts the execution of a session, if one is listening.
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

/// Writes `cancelled` and closes what the session was waiting for, then aborts the
/// stream. The status comes first so the execution that wakes up on the signal
/// already finds the session stopped. A stop that cancels a session logs a
/// `session/finished` event; a logging failure is traced, never propagated.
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
    }
    tx.commit().await.map_err(AppError::Database)?;

    state.stops.signal(session_id);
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
    broadcast(state, &session);
    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_signal_reaches_the_execution_that_registered_first() {
        let stops = Stops::default();
        let session_id = Uuid::new_v4();
        let mut receiver = stops.register(session_id);
        assert!(stops.signal(session_id), "the execution is listening");
        assert!(receiver.try_recv().is_ok(), "the signal arrived");
        assert!(!stops.signal(session_id), "one signal per registration");
    }

    #[tokio::test]
    async fn a_cleared_execution_is_no_longer_listening() {
        let stops = Stops::default();
        let session_id = Uuid::new_v4();
        let _receiver = stops.register(session_id);
        stops.clear(session_id);
        assert!(!stops.signal(session_id));
    }
}
