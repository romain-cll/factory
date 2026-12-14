//! Mistral provider: the only built-in provider for now. The `ModelProvider`
//! trait is the only entry point — no other module may call api.mistral.ai
//! (xtask rule `provider_isolation`). Streaming speaks the same OpenAI-style
//! SSE dialect: one frame per delta, the usage on the closing chunk.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use futures_util::stream::{self, Stream};
use serde::{Deserialize, Serialize};

use shared::error::{AppError, AppResult, ErrorCode};
use shared::model::{self, ChatEvent, ChatRequest, ChatResponse, ChatUsage};

use super::{elapsed_ms, Capability, ModelProvider};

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
            let started = Instant::now();
            let resp = send(http, api_key, &MistralChatRequest::new(req, false)).await?;
            let parsed: MistralChatResponse = resp.json().await.map_err(AppError::Http)?;
            let latency_ms = elapsed_ms(started);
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

    fn chat_stream(
        self: Arc<Self>,
        http: reqwest::Client,
        api_key: String,
        req: ChatRequest,
    ) -> Pin<Box<dyn Stream<Item = AppResult<ChatEvent>> + Send + 'static>> {
        let state = StreamState {
            http,
            api_key,
            request: Some(MistralChatRequest::new(req, true)),
            response: None,
            decoder: SseDecoder::new(),
            pending: VecDeque::new(),
            finished: false,
        };
        Box::pin(stream::unfold(state, step))
    }
}

/// One step of the stream: connect on the first call, then read the body frame
/// by frame and hand out the chunks it completed.
async fn step(mut state: StreamState) -> Option<(AppResult<ChatEvent>, StreamState)> {
    loop {
        if let Some(item) = state.pending.pop_front() {
            return Some((item, state));
        }
        if state.finished {
            return None;
        }
        if let Some(request) = state.request.take() {
            match send(&state.http, &state.api_key, &request).await {
                Ok(response) => state.response = Some(response),
                Err(e) => {
                    state.finished = true;
                    return Some((Err(e), state));
                }
            }
            continue;
        }
        let chunk = match state.response.as_mut() {
            Some(response) => response.chunk().await.map_err(AppError::Http),
            None => Ok(None),
        };
        match chunk {
            Err(e) => {
                state.finished = true;
                return Some((Err(e), state));
            }
            Ok(None) => {
                state.finished = true;
                if let Some(closing) = state.decoder.finish() {
                    return Some((closing, state));
                }
            }
            Ok(Some(bytes)) => state.pending.extend(state.decoder.feed(&bytes)),
        }
    }
}

struct StreamState {
    http: reqwest::Client,
    api_key: String,
    request: Option<MistralChatRequest>,
    response: Option<reqwest::Response>,
    decoder: SseDecoder,
    pending: VecDeque<AppResult<ChatEvent>>,
    finished: bool,
}

/// Turns the provider's server-sent events into neutral chunks. A frame is
/// decoded only once complete, so a multi-byte character split across two
/// network chunks is never mangled.
pub struct SseDecoder {
    buffer: Vec<u8>,
    model: String,
    usage: ChatUsage,
    saw_usage: bool,
}

impl SseDecoder {
    #[must_use]
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            model: String::new(),
            usage: ChatUsage::default(),
            saw_usage: false,
        }
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Vec<AppResult<ChatEvent>> {
        self.buffer
            .extend(chunk.iter().copied().filter(|byte| *byte != b'\r'));
        let mut out = Vec::new();
        while let Some(end) = frame_end(&self.buffer) {
            let frame: Vec<u8> = self.buffer.drain(..end).collect();
            out.extend(self.parse(&String::from_utf8_lossy(&frame)));
        }
        out
    }

    /// Closing chunk, once the body ended: the last known model and usage.
    /// `None` when the provider reported neither.
    pub fn finish(&mut self) -> Option<AppResult<ChatEvent>> {
        if self.model.is_empty() && !self.saw_usage {
            return None;
        }
        Some(Ok(ChatEvent::Done {
            model: std::mem::take(&mut self.model),
            usage: self.usage,
        }))
    }

    fn parse(&mut self, frame: &str) -> Vec<AppResult<ChatEvent>> {
        let mut data = String::new();
        for line in frame.lines() {
            if line.starts_with(':') {
                continue;
            }
            let Some(value) = line.strip_prefix("data:") else {
                continue;
            };
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.trim_start());
        }
        if data.is_empty() || data == "[DONE]" {
            return Vec::new();
        }
        let Ok(parsed) = serde_json::from_str::<MistralStreamChunk>(&data) else {
            return vec![Err(AppError::coded(
                ErrorCode::ProviderCallFailed,
                502,
                "Mistral sent a stream chunk that is not valid JSON".to_string(),
            ))];
        };
        if !parsed.model.is_empty() {
            self.model = parsed.model;
        }
        if let Some(usage) = parsed.usage {
            self.usage = ChatUsage {
                prompt_tokens: usage.input,
                completion_tokens: usage.output,
                total_tokens: usage.total,
            };
            self.saw_usage = true;
        }
        parsed
            .choices
            .into_iter()
            .filter_map(|choice| choice.delta.content)
            .filter(|content| !content.is_empty())
            .map(|content| Ok(ChatEvent::Delta { content }))
            .collect()
    }
}

impl Default for SseDecoder {
    fn default() -> Self {
        Self::new()
    }
}

/// Byte offset just past the first complete frame (a blank line), `\r` having
/// been dropped on the way in.
fn frame_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .map(|start| start + 2)
}

async fn send(
    http: &reqwest::Client,
    api_key: &str,
    body: &MistralChatRequest,
) -> AppResult<reqwest::Response> {
    let resp = http
        .post(MISTRAL_CHAT_URL)
        .bearer_auth(api_key)
        .json(body)
        .send()
        .await
        .map_err(AppError::Http)?;
    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(AppError::coded(
            ErrorCode::ProviderCallFailed,
            502,
            format!("Mistral returned HTTP {status}: {err_body}"),
        ));
    }
    Ok(resp)
}

#[derive(Debug, Serialize)]
struct MistralChatRequest {
    model: String,
    messages: Vec<MistralMessage>,
    max_tokens: u32,
    stream: bool,
}

impl MistralChatRequest {
    fn new(req: ChatRequest, stream: bool) -> Self {
        Self {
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
            stream,
        }
    }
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

#[derive(Debug, Deserialize)]
struct MistralStreamChunk {
    #[serde(default)]
    model: String,
    #[serde(default)]
    choices: Vec<MistralStreamChoice>,
    #[serde(default)]
    usage: Option<MistralUsage>,
}

#[derive(Debug, Deserialize)]
struct MistralStreamChoice {
    delta: MistralDelta,
}

#[derive(Debug, Deserialize)]
struct MistralDelta {
    #[serde(default)]
    content: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delta_of(events: &[AppResult<ChatEvent>]) -> String {
        events
            .iter()
            .filter_map(|event| match event {
                Ok(ChatEvent::Delta { content }) => Some(content.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn decode_une_trame_complete() {
        let mut decoder = SseDecoder::new();
        let events = decoder
            .feed(b"data: {\"model\":\"m\",\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n");
        assert_eq!(delta_of(&events), "hi");
        let closing = decoder.finish().expect("closing chunk");
        match closing {
            Ok(ChatEvent::Done { model, usage }) => {
                assert_eq!(model, "m");
                assert_eq!(usage.total_tokens, 0);
            }
            other => panic!("unexpected closing chunk: {other:?}"),
        }
    }

    #[test]
    fn decode_une_trame_coupee_en_deux() {
        let mut decoder = SseDecoder::new();
        let first = decoder.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"hel");
        assert!(first.is_empty(), "an incomplete frame yields nothing yet");
        let second = decoder.feed(b"lo\"}}]}\n\n");
        assert_eq!(delta_of(&second), "hello");
    }

    #[test]
    fn decode_plusieurs_trames_d_un_seul_chunk() {
        let mut decoder = SseDecoder::new();
        let events = decoder.feed(
            b"data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n\n",
        );
        assert_eq!(delta_of(&events), "ab");
    }

    #[test]
    fn ignore_les_commentaires_et_le_sentinel_done() {
        let mut decoder = SseDecoder::new();
        let events = decoder.feed(b": ping\n\ndata: [DONE]\n\n");
        assert!(events.is_empty());
        assert!(decoder.finish().is_none(), "nothing was reported");
    }

    #[test]
    fn lit_l_usage_du_dernier_chunk() {
        let mut decoder = SseDecoder::new();
        decoder.feed(
            b"data: {\"model\":\"mistral-small-latest\",\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n",
        );
        decoder.feed(
            b"data: {\"model\":\"mistral-small-latest\",\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2,\"total_tokens\":12}}\n\n",
        );
        match decoder.finish().expect("closing chunk") {
            Ok(ChatEvent::Done { model, usage }) => {
                assert_eq!(model, "mistral-small-latest");
                assert_eq!(usage.prompt_tokens, 10);
                assert_eq!(usage.completion_tokens, 2);
                assert_eq!(usage.total_tokens, 12);
            }
            other => panic!("unexpected closing chunk: {other:?}"),
        }
    }

    #[test]
    fn une_trame_invalide_remonte_une_erreur() {
        let mut decoder = SseDecoder::new();
        let events = decoder.feed(b"data: {not json}\n\n");
        assert_eq!(events.len(), 1);
        assert!(events[0].is_err());
    }

    #[test]
    fn un_caractere_multioctet_coupe_reste_intact() {
        let mut decoder = SseDecoder::new();
        let frame = "data: {\"choices\":[{\"delta\":{\"content\":\"中\"}}]}\n\n";
        let bytes = frame.as_bytes();
        let cut = bytes
            .iter()
            .position(|byte| *byte >= 0x80)
            .expect("accented byte")
            + 1;
        assert!(decoder.feed(&bytes[..cut]).is_empty());
        assert_eq!(delta_of(&decoder.feed(&bytes[cut..])), "中");
    }
}
