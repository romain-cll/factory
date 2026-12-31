//! Taking one queued input back out. No button removes a message: editing one
//! written in the session removes it here, then posts the new text, so the
//! session only ever reads the version the person settled on. The same row lock
//! the drain takes decides which of the two wins - the edit or the turn.

use sqlx::types::Json;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::Transcript;
use shared::types::Session;

use super::{broadcast, document, load};
use crate::routes::AppState;

/// Removes one queued input by its id, in any status: while the session runs the
/// execution is between two tool boundaries, so the entry either leaves the queue
/// before the drain reads it or the removal is refused because it is gone.
pub async fn remove_input(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    input_id: Uuid,
) -> AppResult<Session> {
    let mut tx = state.pool.begin().await.map_err(AppError::Database)?;
    let row = sqlx::query!(
        r#"SELECT pending_inputs AS "pending_inputs: Json<Transcript>"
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
    let mut queue = row.pending_inputs.0;
    let before = queue.entries.len();
    queue.entries.retain(|entry| entry.id() != input_id);
    if queue.entries.len() == before {
        return Err(AppError::coded(
            ErrorCode::SessionInputNotFound,
            404,
            format!("input {input_id} is not waiting in session {session_id}"),
        ));
    }
    sqlx::query!(
        r#"UPDATE agent_sessions SET pending_inputs = $3
           WHERE id = $1 AND tenant_id = $2"#,
        session_id,
        tenant_id,
        document(&queue)?
    )
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;
    tx.commit().await.map_err(AppError::Database)?;
    let session = load(state, tenant_id, session_id).await?;
    broadcast(state, &session).await;
    Ok(session)
}
