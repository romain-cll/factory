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

/// One call the model asked for, as the provider exchanges it: `arguments` is a
/// JSON string here, because that is what the wire wants. The transcript keeps
/// the arguments structured and serializes them at projection time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChatToolCall {
    /// Opaque identifier, paired with the `tool` message that answers it.
    pub id: String,
    pub name: String,
    /// JSON object, already serialized.
    pub arguments: String,
}

/// A tool offered to the model for this request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ChatTool {
    pub name: String,
    pub description: String,
    /// JSON schema of the arguments.
    #[schema(value_type = Object)]
    pub input_schema: serde_json::Value,
}

/// A chat message, neutral. `tool_calls` is filled on an assistant message that
/// asks for tools, `tool_call_id` on the `tool` message that answers one.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ChatToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    #[must_use]
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }

    #[must_use]
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }

    /// A finished turn of the model. An empty text is normal when the turn is
    /// nothing but calls.
    #[must_use]
    pub fn assistant(content: impl Into<String>, tool_calls: Vec<ChatToolCall>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.into(),
            tool_calls,
            tool_call_id: None,
        }
    }

    /// The outcome of one call, paired by `call_id`.
    #[must_use]
    pub fn tool(call_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: "tool".to_string(),
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: Some(call_id.into()),
        }
    }
}

/// Neutral request to any chat provider.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub max_tokens: u32,
    pub tools: Vec<ChatTool>,
}

/// Usage of a streamed turn, known when the provider closes the stream.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, ToSchema)]
pub struct ChatUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

/// One chunk of a streamed chat turn: text and call deltas as they arrive, then
/// a single `Done` that closes the turn.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    Delta {
        content: String,
    },
    /// A fragment of one call. `index` says which call of the turn it belongs
    /// to, `id` and `name` arrive on the first fragment of each call only, and
    /// `arguments_delta` must be concatenated in arrival order.
    ToolCallDelta {
        index: u32,
        id: Option<String>,
        name: Option<String>,
        arguments_delta: String,
    },
    Done {
        model: String,
        usage: ChatUsage,
    },
}

/// Assembles the chunks of a streamed turn into the same `ChatResponse` a
/// blocking call returns, so the log, the cost and the posted message stay
/// identical whichever transport the provider uses.
#[derive(Debug, Default)]
pub struct ChatStreamBuilder {
    content: String,
    calls: Vec<ChatToolCall>,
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
            ChatEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
            } => {
                let index = usize::try_from(*index).unwrap_or(usize::MAX);
                while self.calls.len() <= index {
                    self.calls.push(ChatToolCall {
                        id: String::new(),
                        name: String::new(),
                        arguments: String::new(),
                    });
                }
                if let Some(call) = self.calls.get_mut(index) {
                    if let Some(id) = id {
                        call.id.push_str(id);
                    }
                    if let Some(name) = name {
                        call.name.push_str(name);
                    }
                    call.arguments.push_str(arguments_delta);
                }
            }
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
            calls: self.calls,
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
    /// Calls the model asked for during this turn. Empty on a plain answer.
    #[serde(default)]
    pub calls: Vec<ChatToolCall>,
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
        messages.push(ChatMessage::system(mission));
    }
    messages.push(ChatMessage::user(input));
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
            calls: Vec::new(),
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

    fn call_delta(index: u32, id: Option<&str>, name: Option<&str>, args: &str) -> ChatEvent {
        ChatEvent::ToolCallDelta {
            index,
            id: id.map(ToString::to_string),
            name: name.map(ToString::to_string),
            arguments_delta: args.to_string(),
        }
    }

    #[test]
    fn stream_builder_accumulates_calls_by_index() {
        let mut builder = ChatStreamBuilder::new();
        builder.push(&call_delta(
            0,
            Some("call_a"),
            Some("read_thread"),
            "{\"path\":",
        ));
        builder.push(&call_delta(
            1,
            Some("call_b"),
            Some("ask_question"),
            "{\"question\":",
        ));
        builder.push(&call_delta(0, None, None, "\"docs\"}"));
        builder.push(&call_delta(1, None, None, "\"which one?\"}"));
        let resp = builder.finish("mistral-large-latest", 7);
        assert_eq!(resp.calls.len(), 2);
        assert_eq!(resp.calls[0].id, "call_a");
        assert_eq!(resp.calls[0].name, "read_thread");
        assert_eq!(resp.calls[0].arguments, "{\"path\":\"docs\"}");
        assert_eq!(resp.calls[1].id, "call_b");
        assert_eq!(resp.calls[1].arguments, "{\"question\":\"which one?\"}");
    }

    #[test]
    fn stream_builder_keeps_text_and_calls_on_the_same_turn() {
        let mut builder = ChatStreamBuilder::new();
        builder.push(&ChatEvent::Delta {
            content: "Let me look. ".to_string(),
        });
        builder.push(&call_delta(0, Some("call_a"), Some("read_thread"), "{}"));
        builder.push(&ChatEvent::Done {
            model: "mistral-large-latest".to_string(),
            usage: ChatUsage::default(),
        });
        let resp = builder.finish("mistral-large-latest", 3);
        assert_eq!(resp.content, "Let me look. ");
        assert_eq!(resp.calls.len(), 1);
    }

    #[test]
    fn a_call_delta_serializes_in_snake_case() {
        let json =
            serde_json::to_value(call_delta(0, Some("c1"), Some("read_thread"), "{}")).unwrap();
        assert_eq!(json["type"], "tool_call_delta");
        assert_eq!(json["index"], 0);
        assert_eq!(json["arguments_delta"], "{}");
    }

    #[test]
    fn a_plain_message_carries_no_tool_field() {
        let json = serde_json::to_value(ChatMessage::user("hi")).unwrap();
        assert_eq!(json["role"], "user");
        assert!(json.get("tool_calls").is_none());
        assert!(json.get("tool_call_id").is_none());
    }

    #[test]
    fn a_tool_message_carries_its_call_id() {
        let json = serde_json::to_value(ChatMessage::tool("call_a", "result")).unwrap();
        assert_eq!(json["role"], "tool");
        assert_eq!(json["tool_call_id"], "call_a");
    }
}
