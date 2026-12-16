//! Direct model call (no agent) via the gateway: `POST /api/v1/model/call`
//! with the `id` of the secret (which carries the provider). The API key is decrypted
//! server-side in the gateway, never client-side. The call is logged in
//! `events` (category `model`, type `call`) with `provider` + `secret_id`.

use axum::{
    extract::{Extension, State},
    Json,
};
use validator::Validate;

use shared::{
    error::{AppError, AppResult},
    model::{self, ChatMessage, ChatResponse, ModelCallRequest},
    types::ProviderInfo,
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::models::Turn;
use crate::routes::AppState;

#[utoipa::path(post, path = "/api/v1/model/call", tag = "model", request_body = shared::model::ModelCallRequest, responses((status = 200, description = "Model response", body = shared::model::ChatResponse), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 422, description = "Validation error", body = shared::error::ErrorResponse)))]
pub async fn call_model(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<ModelCallRequest>,
) -> AppResult<Json<ChatResponse>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let messages = vec![ChatMessage::user(payload.prompt.clone())];
    let call = state
        .gateway
        .chat_for_key(
            &state.pool,
            &state.master_key,
            tenant_id,
            payload.key,
            Turn {
                model: payload.model.clone(),
                messages,
                tools: Vec::new(),
            },
        )
        .await?;

    let mut data = model::model_call_event_data(&call.response);
    data["provider"] = serde_json::json!(call.provider);
    data["secret_id"] = serde_json::json!(payload.key);
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, actor_account_id, category, type, data)
           VALUES ($1, $2, 'model', 'call', $3)"#,
        tenant_id,
        auth.0,
        data
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    Ok(Json(call.response))
}

#[utoipa::path(get, path = "/api/v1/providers", tag = "model", responses((status = 200, description = "Built-in providers", body = [shared::types::ProviderInfo]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_providers(State(state): State<AppState>) -> Json<Vec<ProviderInfo>> {
    Json(state.gateway.list())
}
