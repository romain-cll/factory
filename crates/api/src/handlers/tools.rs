//! The tool registry as the API holds it: the same specs the engine offers the
//! provider, served to the desktop and written into the `OpenAPI` contract, so
//! the three can never drift apart. The registry is global, not per workspace:
//! the route sits behind the same auth middleware as the rest of /api/v1.

use axum::Json;

use shared::tool::ToolSpec;

#[utoipa::path(get, path = "/api/v1/tools", tag = "tools", responses((status = 200, description = "The tools an agent can call", body = [shared::tool::ToolSpec]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_tools() -> Json<Vec<ToolSpec>> {
    Json(crate::tools::specs())
}
