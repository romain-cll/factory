//! The humans of the workspace, so a mention `<@uuid>` can be resolved to a name
//! in the interface. The email stays out: a member list is not a directory, and
//! the same names are what a provider never receives.

use axum::{
    extract::{Extension, State},
    Json,
};

use shared::{
    error::{AppError, AppResult},
    types::Member,
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

#[utoipa::path(get, path = "/api/v1/members", tag = "members", responses((status = 200, description = "Humans of the workspace", body = [shared::types::Member]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_members(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<Member>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let members = sqlx::query_as!(
        Member,
        r#"SELECT a.id, a.name, a.unique_username
           FROM workspace_members w
           JOIN accounts a ON a.id = w.account_id
           WHERE w.tenant_id = $1 AND w.archived_at IS NULL AND a.archived_at IS NULL
           ORDER BY a.name"#,
        tenant_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(members))
}
