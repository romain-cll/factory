//! Appel modèle (provider Mistral) : DTOs du contrat public, DTOs du provider,
//! calcul du coût et construction du journal `events` (category `model`, type `call`).
//! La clé provider ne transite jamais par le client : elle est déchiffrée côté serveur.

use serde::{Deserialize, Serialize};
use validator::Validate;

/// Endpoint chat de Mistral.
pub const MISTRAL_CHAT_URL: &str = "https://api.mistral.ai/v1/chat/completions";

/// Modèle utilisé si la requête n'en précise pas.
pub const DEFAULT_MODEL: &str = "mistral-small-latest";

/// Nom du secret (niveau workspace) contenant la clé API Mistral.
pub const SECRET_NAME_API_KEY: &str = "mistral_api_key";

/// `max_tokens` envoyé au provider pour un appel de test.
pub const DEFAULT_MAX_TOKENS: u32 = 1024;

/// Requête publique d'un appel modèle (API + desktop).
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ModelCallRequest {
    #[validate(length(min = 1, max = 8_000))]
    pub prompt: String,
    #[validate(length(max = 100))]
    pub model: Option<String>,
}

/// Réponse publique d'un appel modèle (contenu + usage + coût journalisé).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCallResponse {
    pub model: String,
    pub content: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    pub cost_eur: Option<f64>,
    pub latency_ms: u64,
}

/// Corps de requête vers le provider Mistral.
#[derive(Debug, Serialize)]
pub struct MistralChatRequest {
    pub model: String,
    pub messages: Vec<MistralMessage>,
    pub max_tokens: u32,
}

#[derive(Debug, Serialize)]
pub struct MistralMessage {
    pub role: String,
    pub content: String,
}

/// Réponse du provider Mistral (champs utiles uniquement).
#[derive(Debug, Deserialize)]
pub struct MistralChatResponse {
    pub model: String,
    pub choices: Vec<MistralChoice>,
    pub usage: MistralUsage,
}

#[derive(Debug, Deserialize)]
pub struct MistralChoice {
    pub message: MistralReplyMessage,
}

#[derive(Debug, Deserialize)]
pub struct MistralReplyMessage {
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct MistralUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

/// Prix indicatifs Mistral en EUR par million de tokens (entrée, sortie).
/// À mettre à jour quand les tarifs officiels changent ; `None` = modèle inconnu.
fn pricing_eur_per_million(model: &str) -> Option<(f64, f64)> {
    match model {
        "mistral-small-latest" => Some((0.15, 0.60)),
        "mistral-medium-latest" => Some((0.40, 2.00)),
        "mistral-large-latest" => Some((2.00, 6.00)),
        _ => None,
    }
}

/// Coût estimé en EUR d'un appel. `None` si le modèle n'a pas de tarif connu.
#[must_use]
pub fn cost_eur(model: &str, prompt_tokens: u32, completion_tokens: u32) -> Option<f64> {
    let (input_eur, output_eur) = pricing_eur_per_million(model)?;
    Some(
        (f64::from(prompt_tokens) * input_eur + f64::from(completion_tokens) * output_eur)
            / 1_000_000.0,
    )
}

/// Construit le `data` jsonb de l'event `model.call`. Ne contient jamais le prompt
/// ni la réponse : le journal n'est pas un lieu de stockage de contenu utilisateur.
#[must_use]
pub fn model_call_event_data(resp: &ModelCallResponse) -> serde_json::Value {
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

/// Construit les messages envoyés au provider pour un run d'agent :
/// la mission de l'agent en `system`, l'input du déclencheur en `user`.
/// Une mission vide n'envoie pas de message system.
#[must_use]
pub fn build_agent_messages(mission: &str, input: &str) -> Vec<MistralMessage> {
    let mut messages = Vec::new();
    if !mission.trim().is_empty() {
        messages.push(MistralMessage {
            role: "system".to_string(),
            content: mission.to_string(),
        });
    }
    messages.push(MistralMessage {
        role: "user".to_string(),
        content: input.to_string(),
    });
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_response() -> ModelCallResponse {
        ModelCallResponse {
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
