//! Contrat neutre d'appel aux modèles (provider-agnostique) : c'est ce que voit le
//! trait `ModelProvider` côté API. Le client ne voit que l'HTTP (`ModelCallRequest`).
//! La clé provider est référencée par l'`id` du secret en base, jamais par sa valeur.
//! Journal `events` (category `model`, type `call`) : usage, coût estimé, latence,
//! `provider` et `secret_id` — jamais le prompt ni la réponse.

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

/// Modèle par défaut quand la requête n'en précise pas (premier du catalogue provider).
pub const DEFAULT_MAX_TOKENS: u32 = 1024;

/// Appel manuel au modèle (HTTP). `key` = id du secret ; `model` = nom du modèle
/// chez le provider de cette clé (ex. `mistral-small-latest`), défaut = premier du catalogue.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ModelCallRequest {
    pub key: Uuid,
    #[validate(length(max = 100))]
    pub model: Option<String>,
    #[validate(length(min = 1, max = 8_000))]
    pub prompt: String,
}

/// Un message de chat, neutre (rôle + contenu).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// Requête neutre vers n'importe quel provider chat.
#[derive(Debug, Clone, Serialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub max_tokens: u32,
}

/// Réponse neutre d'un provider chat. `cost_eur` n'est jamais affiché dans l'`UI`
/// (tarifs indicatifs) : il sert uniquement au journal `events` et aux futurs
/// disjoncteurs par clé.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatResponse {
    pub model: String,
    pub content: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    pub cost_eur: Option<f64>,
    pub latency_ms: u64,
}

/// Prix indicatifs en EUR par million de tokens (entrée, sortie), réservés au calcul
/// interne du coût journalisé. Ne jamais exposer dans l'UI ni l'API publique.
fn pricing_eur_per_million(model: &str) -> Option<(f64, f64)> {
    match model {
        "mistral-small-latest" => Some((0.15, 0.60)),
        "mistral-medium-latest" => Some((0.40, 2.00)),
        "mistral-large-latest" => Some((2.00, 6.00)),
        _ => None,
    }
}

/// Coût estimé en EUR d'un appel (journal uniquement). `None` si tarif inconnu.
#[must_use]
pub fn cost_eur(model: &str, prompt_tokens: u32, completion_tokens: u32) -> Option<f64> {
    let (input_eur, output_eur) = pricing_eur_per_million(model)?;
    Some(
        (f64::from(prompt_tokens) * input_eur + f64::from(completion_tokens) * output_eur)
            / 1_000_000.0,
    )
}

/// Construit les messages d'un run d'agent : mission en `system`, input en `user`.
/// Une mission vide n'envoie pas de message system.
#[must_use]
pub fn build_agent_messages(mission: &str, input: &str) -> Vec<ChatMessage> {
    let mut messages = Vec::new();
    if !mission.trim().is_empty() {
        messages.push(ChatMessage {
            role: "system".to_string(),
            content: mission.to_string(),
        });
    }
    messages.push(ChatMessage {
        role: "user".to_string(),
        content: input.to_string(),
    });
    messages
}

/// `data` jsonb de l'event `model.call`. Ne contient jamais le prompt ni la réponse.
/// `provider` et `secret_id` sont ajoutés par l'appelant (handler).
#[must_use]
pub fn model_call_event_data(resp: &ChatResponse) -> serde_json::Value {
    serde_json::json!({
        "model": resp.model,
        "usage": {
            "prompt_tokens": resp.prompt_tokens,
            "completion_tokens": resp.completion_tokens,
            "total_tokens": resp.total_tokens,
        },
        "cost_eur": resp.cost_eur,
        "latency_ms": resp.latency_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_response() -> ChatResponse {
        ChatResponse {
            model: "mistral-small-latest".to_string(),
            content: "bonjour".to_string(),
            prompt_tokens: 1_000_000,
            completion_tokens: 500_000,
            total_tokens: 1_500_000,
            cost_eur: None,
            latency_ms: 42,
        }
    }

    #[test]
    fn cost_small_connu() {
        let cost = cost_eur("mistral-small-latest", 1_000_000, 500_000).unwrap();
        let expected = 0.15 + 0.60 * 0.5;
        assert!((cost - expected).abs() < 1e-9);
    }

    #[test]
    fn cost_modele_inconnu_est_none() {
        assert!(cost_eur("modele-inconnu", 10, 10).is_none());
    }

    #[test]
    fn cost_zero_tokens() {
        assert_eq!(cost_eur("mistral-small-latest", 0, 0), Some(0.0));
    }

    #[test]
    fn agent_messages_ont_mission_en_system_et_input_en_user() {
        let messages = build_agent_messages("Tu es un agent de veille.", "résume ceci");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "system");
        assert_eq!(messages[0].content, "Tu es un agent de veille.");
        assert_eq!(messages[1].role, "user");
        assert_eq!(messages[1].content, "résume ceci");
    }

    #[test]
    fn agent_messages_sans_mission() {
        let messages = build_agent_messages("   ", "salut");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].role, "user");
    }

    #[test]
    fn event_data_ne_contient_ni_prompt_ni_reponse() {
        let mut resp = sample_response();
        resp.content = "CONTENU_SECRET_DE_LA_REPONSE".to_string();
        let data = model_call_event_data(&resp);
        let serialized = data.to_string();
        assert!(!serialized.contains("CONTENU_SECRET_DE_LA_REPONSE"));
        assert_eq!(data["model"], "mistral-small-latest");
        assert_eq!(data["usage"]["total_tokens"], 1_500_000);
        assert_eq!(data["latency_ms"], 42);
    }
}
