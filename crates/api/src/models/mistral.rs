//! Mistral provider: the only built-in provider for now. The `ModelProvider`
//! trait is the only entry point — no other module may call api.mistral.ai
//! (xtask rule `provider_isolation`).

use std::future::Future;
use std::pin::Pin;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use shared::error::{AppError, AppResult, ErrorCode};
use shared::model::{self, ChatRequest, ChatResponse};

use super::{Capability, ModelProvider};

const MISTRAL_CHAT_URL: &str = "https://api.mistral.ai/v1/chat/completions";
const MISTRAL_MODELS: &[&str] = &[
    "mistral-small-latest",
    "mistral-medium-latest",
    "mistral-large-latest",
];

pub struct MistralProvider;

impl ModelProvider for MistralProvider {
    fn id(&self) -> &'static str {
        "mistral"
    }

    fn name(&self) -> &'static str {
        "Mistral AI"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Chat]
    }

    fn models(&self) -> &'static [&'static str] {
        MISTRAL_MODELS
    }

    fn chat<'a>(
        &'a self,
        http: &'a reqwest::Client,
        api_key: &'a str,
        req: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'a>> {
        Box::pin(async move {
            let body = MistralChatRequest {
                model: req.model,
                messages: req
                    .messages
                    .into_iter()
                    .map(|m| MistralMessage {
                        role: m.role,
                        content: m.content,
                    })
                    .collect(),
                max_tokens: req.max_tokens,
            };
            let started = Instant::now();
            let resp = http
                .post(MISTRAL_CHAT_URL)
                .bearer_auth(api_key)
                .json(&body)
                .send()
                .await
                .map_err(AppError::Http)?;
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let status = resp.status();
            if !status.is_success() {
                let err_body = resp.text().await.unwrap_or_default();
                return Err(AppError::coded(
                    ErrorCode::ProviderCallFailed,
                    502,
                    format!("Mistral returned HTTP {status}: {err_body}"),
                ));
            }
            let parsed: MistralChatResponse = resp.json().await.map_err(AppError::Http)?;
            let usage = parsed.usage;
            let cost = model::cost_eur(&parsed.model, usage.input, usage.output);
            Ok(ChatResponse {
                model: parsed.model,
                content: parsed
                    .choices
                    .first()
                    .map_or_else(String::new, |c| c.message.content.clone()),
                prompt_tokens: usage.input,
                completion_tokens: usage.output,
                total_tokens: usage.total,
                cost_eur: cost,
                latency_ms,
            })
        })
    }
}

#[derive(Debug, Serialize)]
struct MistralChatRequest {
    model: String,
    messages: Vec<MistralMessage>,
    max_tokens: u32,
}

#[derive(Debug, Serialize)]
struct MistralMessage {
    role: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct MistralChatResponse {
    model: String,
    choices: Vec<MistralChoice>,
    usage: MistralUsage,
}

#[derive(Debug, Deserialize)]
struct MistralChoice {
    message: MistralReplyMessage,
}

#[derive(Debug, Deserialize)]
struct MistralReplyMessage {
    content: String,
}

#[derive(Debug, Deserialize)]
struct MistralUsage {
    #[serde(rename = "prompt_tokens")]
    input: u32,
    #[serde(rename = "completion_tokens")]
    output: u32,
    #[serde(rename = "total_tokens")]
    total: u32,
}
