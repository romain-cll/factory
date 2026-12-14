//! Neutral model-call contract (provider-agnostic): this is what the `ModelProvider`
//! trait sees on the API side. The client only sees HTTP (`ModelCallRequest`).
//! The provider key is referenced by the `id` of the secret in the database, never by its value.
//! `events` log (category `model`, type `call`): usage, estimated cost, latency,
//! `provider` and `secret_id` — never the prompt or the response.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

/// Default model when the request does not specify one (first in the provider catalog).
pub const DEFAULT_MAX_TOKENS: u32 = 1024;

/// Manual model call (HTTP). `key` = secret id; `model` = model name at the provider
/// of this key (e.g. `mistral-small-latest`), default = first in the catalog.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct ModelCallRequest {
    #[schema(value_type = uuid::Uuid)]
    pub key: Uuid,
    #[validate(length(max = 100))]
    pub model: Option<String>,
    #[validate(length(min = 1, max = 8_000))]
    pub prompt: String,
}

/// A chat message, neutral (role + content).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// Neutral request to any chat provider.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub max_tokens: u32,
}

/// Usage of a streamed turn, known when the provider closes the stream.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, ToSchema)]
pub struct ChatUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

/// One chunk of a streamed chat turn: text deltas, then a single `Done`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    Delta { content: String },
    Done { model: String, usage: ChatUsage },
}

/// Assembles the chunks of a streamed turn into the same `ChatResponse` a
/// blocking call returns, so the log, the cost and the posted message stay
/// identical whichever transport the provider uses.
#[derive(Debug, Default)]
pub struct ChatStreamBuilder {
    content: String,
    model: Option<String>,
    usage: ChatUsage,
}

impl ChatStreamBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, event: &ChatEvent) {
        match event {
            ChatEvent::Delta { content } => self.content.push_str(content),
            ChatEvent::Done { model, usage } => {
                if !model.is_empty() {
                    self.model = Some(model.clone());
                }
                self.usage = *usage;
            }
        }
    }

    /// Response of a finished stream. The model falls back to the requested one
    /// when the provider never reported it (no `Done`, or a `Done` without model).
    #[must_use]
    pub fn finish(self, requested_model: &str, latency_ms: u64) -> ChatResponse {
        let model = self.model.unwrap_or_else(|| requested_model.to_string());
        ChatResponse {
            cost_eur: cost_eur(
                &model,
                self.usage.prompt_tokens,
                self.usage.completion_tokens,
            ),
            model,
            content: self.content,
            prompt_tokens: self.usage.prompt_tokens,
            completion_tokens: self.usage.completion_tokens,
            total_tokens: self.usage.total_tokens,
            latency_ms,
        }
    }
}

/// Neutral response from a chat provider. `cost_eur` is never displayed in the `UI`
/// (indicative pricing): it is used only for the `events` log and for future
/// per-key circuit breakers.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ChatResponse {
    pub model: String,
    pub content: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    pub cost_eur: Option<f64>,
    pub latency_ms: u64,
}

/// Indicative prices in EUR per million tokens (input, output), reserved for the
/// internal computation of the logged cost. Never expose in the UI or the public API.
fn pricing_eur_per_million(model: &str) -> Option<(f64, f64)> {
    match model {
        "mistral-small-latest" => Some((0.15, 0.60)),
        "mistral-medium-latest" => Some((0.40, 2.00)),
        "mistral-large-latest" => Some((2.00, 6.00)),
        _ => None,
    }
}

/// Estimated cost in EUR of a call (logging only). `None` if pricing is unknown.
#[must_use]
pub fn cost_eur(model: &str, prompt_tokens: u32, completion_tokens: u32) -> Option<f64> {
    let (input_eur, output_eur) = pricing_eur_per_million(model)?;
    Some(
        (f64::from(prompt_tokens) * input_eur + f64::from(completion_tokens) * output_eur)
            / 1_000_000.0,
    )
}

/// Builds the messages of an agent run: mission in `system`, input in `user`.
/// An empty mission sends no system message.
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

/// `data` jsonb of the `model.call` event. Never contains the prompt or the response.
/// `provider` and `secret_id` are added by the caller (handler).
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
            content: "hello".to_string(),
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
        assert!(cost_eur("unknown-model", 10, 10).is_none());
    }

    #[test]
    fn cost_zero_tokens() {
        assert_eq!(cost_eur("mistral-small-latest", 0, 0), Some(0.0));
    }

    #[test]
    fn agent_messages_ont_mission_en_system_et_input_en_user() {
        let messages = build_agent_messages("You are a monitoring agent.", "summarize this");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "system");
        assert_eq!(messages[0].content, "You are a monitoring agent.");
        assert_eq!(messages[1].role, "user");
        assert_eq!(messages[1].content, "summarize this");
    }

    #[test]
    fn agent_messages_sans_mission() {
        let messages = build_agent_messages("   ", "hi");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].role, "user");
    }

    #[test]
    fn stream_builder_concatene_les_deltas_et_garde_l_usage_final() {
        let mut builder = ChatStreamBuilder::new();
        builder.push(&ChatEvent::Delta {
            content: "bon".to_string(),
        });
        builder.push(&ChatEvent::Delta {
            content: "jour".to_string(),
        });
        builder.push(&ChatEvent::Delta {
            content: " toi".to_string(),
        });
        builder.push(&ChatEvent::Done {
            model: "mistral-small-latest".to_string(),
            usage: ChatUsage {
                prompt_tokens: 10,
                completion_tokens: 3,
                total_tokens: 13,
            },
        });
        let resp = builder.finish("mistral-large-latest", 120);
        assert_eq!(resp.content, "bonjour toi");
        assert_eq!(resp.model, "mistral-small-latest");
        assert_eq!(resp.total_tokens, 13);
        assert_eq!(resp.latency_ms, 120);
        assert_eq!(
            resp.cost_eur,
            cost_eur("mistral-small-latest", 10, 3),
            "the cost follows the model reported by the provider"
        );
    }

    #[test]
    fn stream_builder_retombe_sur_le_modele_demande() {
        let mut builder = ChatStreamBuilder::new();
        builder.push(&ChatEvent::Delta {
            content: "hi".to_string(),
        });
        let resp = builder.finish("self-hosted-llama", 5);
        assert_eq!(resp.model, "self-hosted-llama");
        assert_eq!(resp.total_tokens, 0);
        assert_eq!(resp.cost_eur, None, "no usage and no catalog means no cost");
    }

    #[test]
    fn stream_builder_ignore_un_modele_vide_dans_done() {
        let mut builder = ChatStreamBuilder::new();
        builder.push(&ChatEvent::Done {
            model: String::new(),
            usage: ChatUsage {
                prompt_tokens: 1,
                completion_tokens: 2,
                total_tokens: 3,
            },
        });
        let resp = builder.finish("mistral-large-latest", 1);
        assert_eq!(resp.model, "mistral-large-latest");
        assert_eq!(resp.total_tokens, 3, "the usage still counts");
    }

    #[test]
    fn chat_event_serialise_en_tag_snake_case() {
        let delta = serde_json::to_string(&ChatEvent::Delta {
            content: "a".to_string(),
        })
        .unwrap();
        assert_eq!(delta, r#"{"type":"delta","content":"a"}"#);
        let done = serde_json::to_string(&ChatEvent::Done {
            model: "m".to_string(),
            usage: ChatUsage::default(),
        })
        .unwrap();
        assert!(done.starts_with(r#"{"type":"done","model":"m""#));
    }

    #[test]
    fn event_data_ne_contient_ni_prompt_ni_reponse() {
        let mut resp = sample_response();
        resp.content = "SECRET_RESPONSE_CONTENT".to_string();
        let data = model_call_event_data(&resp);
        let serialized = data.to_string();
        assert!(!serialized.contains("SECRET_RESPONSE_CONTENT"));
        assert_eq!(data["model"], "mistral-small-latest");
        assert_eq!(data["usage"]["total_tokens"], 1_500_000);
        assert_eq!(data["latency_ms"], 42);
    }
}
