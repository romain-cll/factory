//! Workspaces the authenticated account belongs to.

use axum::{
    extract::{Extension, State},
    Json,
};

use shared::{
    error::{AppError, AppResult},
    types::Workspace,
};

use crate::middleware::auth::AuthAccount;
use crate::routes::AppState;

#[utoipa::path(get, path = "/api/v1/workspaces", tag = "workspaces", responses((status = 200, description = "Workspaces of the account", body = [shared::types::Workspace]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_workspaces(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<Workspace>>> {
    let workspaces = sqlx::query_as!(
        Workspace,
        r#"SELECT w.id, w.name, w.created_at
           FROM workspaces w
           JOIN workspace_members m ON m.tenant_id = w.id
           WHERE m.account_id = $1 AND m.archived_at IS NULL AND w.archived_at IS NULL
           ORDER BY w.created_at"#,
        auth.0
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(workspaces))
}
