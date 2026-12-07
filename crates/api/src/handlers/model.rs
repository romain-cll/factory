//! Appel modèle : la clé provider est déchiffrée côté serveur (jamais côté client),
//! l'appel part vers Mistral, et chaque appel est journalisé dans `events`
//! (category `model`, type `call`) avec usage, coût et latence.

use std::time::Instant;

use axum::{
    extract::{Extension, State},
    Json,
};
use validator::Validate;

use shared::{
    crypto,
    error::{AppError, AppResult},
    model::{
        self, MistralChatRequest, MistralChatResponse, MistralMessage, ModelCallRequest,
        ModelCallResponse, DEFAULT_MAX_TOKENS, DEFAULT_MODEL, MISTRAL_CHAT_URL,
        SECRET_NAME_API_KEY,
    },
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

pub async fn call_model(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Json(payload): Json<ModelCallRequest>,
) -> AppResult<Json<ModelCallResponse>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;

    let ciphertext = sqlx::query_scalar!(
        r#"SELECT ciphertext FROM secrets
           WHERE tenant_id = $1 AND name = $2
             AND group_id IS NULL AND agent_id IS NULL
             AND workflow_id IS NULL AND step_key IS NULL"#,
        tenant_id,
        SECRET_NAME_API_KEY
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::NotFound(format!(
            "secret « {SECRET_NAME_API_KEY} » non enregistré pour ce workspace"
        ))
    })?;

    let api_key_bytes = crypto::decrypt(&ciphertext, &state.master_key)?;
    let api_key = String::from_utf8(api_key_bytes)
        .map_err(|_| AppError::Crypto("la clé provider enregistrée n'est pas de l'UTF-8".into()))?;

    let model_name = payload
        .model
        .clone()
        .unwrap_or_else(|| DEFAULT_MODEL.to_string());
    let body = MistralChatRequest {
        model: model_name,
        messages: vec![MistralMessage {
            role: "user".to_string(),
            content: payload.prompt.clone(),
        }],
        max_tokens: DEFAULT_MAX_TOKENS,
    };

    let started = Instant::now();
    let resp = state
        .http
        .post(MISTRAL_CHAT_URL)
        .bearer_auth(&api_key)
        .json(&body)
        .send()
        .await
        .map_err(AppError::Http)?;
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!(
            "Mistral a répondu HTTP {status}: {err_body}"
        )));
    }
    let parsed: MistralChatResponse = resp.json().await.map_err(AppError::Http)?;

    let content = parsed
        .choices
        .first()
        .map_or_else(String::new, |c| c.message.content.clone());
    let usage = parsed.usage;
    let cost_eur = model::cost_eur(&parsed.model, usage.prompt_tokens, usage.completion_tokens);
    let response = ModelCallResponse {
        model: parsed.model,
        content,
        prompt_tokens: usage.prompt_tokens,
        completion_tokens: usage.completion_tokens,
        total_tokens: usage.total_tokens,
        cost_eur,
        latency_ms,
    };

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
