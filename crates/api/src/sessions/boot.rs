//! Restart reconciliation. A `running` row whose lease is EXPIRED — or that never
//! got one — is provably orphaned: no live worker holds it, so it becomes
//! `failed(interrupted)` with its unanswered calls closed, which keeps the
//! transcript valid. A `running` row with a FRESH lease is left untouched: another
//! worker owns it (docs/architecture-execution.md, D6). The replay — re-enqueue
//! instead of fail — is roadmap step 6, not this one. `waiting_user` survives
//! untouched either way: its pending call is in the transcript, so the question is
//! shown again and the answer resumes the session.

use chrono::Utc;
use sqlx::types::Json;
use uuid::Uuid;

use super::document;
use sqlx::PgPool;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::transcript::Transcript;

const INTERRUPTED: &str = "the API restarted during this execution";

/// Marks every execution the restart killed. Returns how many were reconciled.
/// The boot sweeps every workspace (None); a test scopes the sweep to its own
/// workspace, because it shares the database with other tests running in
/// parallel and must not touch their sessions. Only `running` rows with an
/// expired or missing lease are swept; a fresh lease means another worker owns
/// the execution and the row is left alone.
pub async fn reconcile(pool: &PgPool, tenant_id: Option<Uuid>) -> AppResult<usize> {
    let rows = sqlx::query!(
        r#"UPDATE agent_sessions
           SET status = 'failed', error_code = $1, error_message = $2, last_activity_at = now()
           WHERE status = 'running'
             AND (lease_expires_at IS NULL OR lease_expires_at < now())
             AND ($3::uuid IS NULL OR tenant_id = $3)
           RETURNING id, transcript AS "transcript: Json<Transcript>""#,
        ErrorCode::Interrupted.as_str(),
        INTERRUPTED,
        tenant_id
    )
    .fetch_all(pool)
    .await
    .map_err(AppError::Database)?;

    for row in &rows {
        let mut transcript = row.transcript.0.clone();
        if transcript.close_unanswered("interrupted", Utc::now()) == 0 {
            continue;
        }
        transcript
            .validate()
            .map_err(|e| AppError::Internal(format!("invalid transcript: {e}")))?;
        sqlx::query!(
            r#"UPDATE agent_sessions SET transcript = $2 WHERE id = $1"#,
            row.id,
            document(&transcript)?
        )
        .execute(pool)
        .await
        .map_err(AppError::Database)?;
    }
    Ok(rows.len())
}
