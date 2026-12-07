//! Passerelle modèles : un seul provider câblé pour l'instant (Mistral).
//! Le nom du secret (`mistral_api_key`) sert de clé de dispatch ; d'autres
//! providers (`OpenAI`, Anthropic, Ollama…) s'ajouteront ici derrière un trait.
//! La clé est déchiffrée dans cette fonction, jamais côté client, et n'est jamais loggée.
//! Cette fonction ne journalise rien : l'appelant écrit l'event `model.call`.

use std::time::Instant;

use uuid::Uuid;

use shared::{
    crypto,
    error::{AppError, AppResult},
    model::{
        self, MistralChatRequest, MistralChatResponse, MistralMessage, ModelCallResponse,
        DEFAULT_MAX_TOKENS, DEFAULT_MODEL, MISTRAL_CHAT_URL, SECRET_NAME_API_KEY,
    },
};

use crate::routes::AppState;

/// Appelle Mistral avec la clé API du workspace, un modèle (défaut si `None`)
/// et des messages déjà construits. Retourne contenu + usage + coût + latence.
pub async fn call_mistral(
    state: &AppState,
    tenant_id: Uuid,
    model: Option<String>,
    messages: Vec<MistralMessage>,
) -> AppResult<ModelCallResponse> {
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

    let body = MistralChatRequest {
        model: model.unwrap_or_else(|| DEFAULT_MODEL.to_string()),
        messages,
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

    let usage = parsed.usage;
    let cost_eur = model::cost_eur(&parsed.model, usage.prompt_tokens, usage.completion_tokens);
    Ok(ModelCallResponse {
        model: parsed.model,
        content: parsed
            .choices
            .first()
            .map_or_else(String::new, |c| c.message.content.clone()),
        prompt_tokens: usage.prompt_tokens,
        completion_tokens: usage.completion_tokens,
        total_tokens: usage.total_tokens,
        cost_eur,
        latency_ms,
    })
}
