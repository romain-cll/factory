//! Appel modèle direct (sans agent) : la clé provider est déchiffrée côté serveur,
//! l'appel part vers le provider via la passerelle, et l'appel est journalisé dans
//! `events` (category `model`, type `call`) avec usage, coût et latence.

use axum::{
    extract::{Extension, State},
    Json,
};
use validator::Validate;

use shared::{
    error::{AppError, AppResult},
    model::{self, MistralMessage, ModelCallRequest, ModelCallResponse},
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::{models, routes::AppState};

pub async fn call_model(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<ModelCallRequest>,
) -> AppResult<Json<ModelCallResponse>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let messages = vec![MistralMessage {
        role: "user".to_string(),
        content: payload.prompt.clone(),
    }];
    let response = models::call_mistral(&state, tenant_id, payload.model.clone(), messages).await?;

    sqlx::query!(
        r#"INSERT INTO events (tenant_id, actor_account_id, category, type, data)
           VALUES ($1, $2, 'model', 'call', $3)"#,
        tenant_id,
        auth.0,
        model::model_call_event_data(&response)
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;

    Ok(Json(response))
}
