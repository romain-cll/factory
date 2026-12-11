use axum::{response::IntoResponse, Json};

use shared::types::HealthResponse;

#[utoipa::path(get, path = "/api/v1/health", tag = "health", responses((status = 200, description = "Service health", body = shared::types::HealthResponse)))]
pub async fn health() -> impl IntoResponse {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}
