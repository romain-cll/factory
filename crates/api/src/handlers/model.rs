//! Appel modèle direct (sans agent) via la gateway : `POST /api/v1/model/call`
//! avec l'`id` du secret (qui porte le provider). La clé API est déchiffrée côté
//! serveur dans la gateway, jamais côté client. L'appel est journalisé dans
//! `events` (category `model`, type `call`) avec `provider` + `secret_id`.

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
use crate::routes::AppState;

pub async fn call_model(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<ModelCallRequest>,
) -> AppResult<Json<ChatResponse>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let messages = vec![ChatMessage {
        role: "user".to_string(),
        content: payload.prompt.clone(),
    }];
    let call = state
        .gateway
        .chat_for_key(
            &state.pool,
            &state.master_key,
            tenant_id,
            payload.key,
            payload.model.clone(),
            messages,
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

pub async fn list_providers(State(state): State<AppState>) -> Json<Vec<ProviderInfo>> {
    Json(state.gateway.list())
}
