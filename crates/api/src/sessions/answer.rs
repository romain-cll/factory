//! Answering the question a session is waiting for: the text a person writes
//! becomes the result of the open call, which closes the transcript and lets the
//! session resume with a fresh execution.

use chrono::Utc;
use sqlx::types::Json;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::{Entry, Transcript};
use shared::types::{Session, SessionStatus};

use super::{document, load, wake};
use crate::routes::AppState;

/// Resolves the pending call of a session in `waiting_user`, then wakes it.
pub async fn answer(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    text: String,
) -> AppResult<Session> {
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
    if row.status != SessionStatus::WaitingUser {
        return Err(AppError::coded(
            ErrorCode::SessionNotWaiting,
            409,
            format!("session {session_id} is not waiting for an answer"),
        ));
    }

    let mut transcript = row.transcript.0;
    let open = transcript.unanswered_calls();
    let [call] = open.as_slice() else {
        return Err(AppError::Internal(format!(
            "session {session_id} waits on {} calls, not one",
            open.len()
        )));
    };
    let entry = Entry::Tool {
        id: Uuid::new_v4(),
        at: Utc::now(),
        call_id: call.id.clone(),
        name: call.name.clone(),
        content: text,
        is_error: false,
    };
    transcript.entries.push(entry);
    transcript
        .validate()
        .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
    sqlx::query!(
        r#"UPDATE agent_sessions
           SET transcript = $3, status = 'done', error_code = NULL, error_message = NULL,
               last_activity_at = now()
           WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id,
        document(&transcript)?
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;

    wake(state, tenant_id, session_id).await?;
    load(state, tenant_id, session_id).await
}
