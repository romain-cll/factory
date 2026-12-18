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
use shared::model::{
    self, ChatEvent, ChatMessage, ChatRequest, ChatResponse, ChatTool, ChatToolCall, ChatUsage,
};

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
            let (content, calls) = parsed
                .choices
                .into_iter()
                .next()
                .map_or_else(|| (String::new(), Vec::new()), MistralChoice::into_parts);
            Ok(ChatResponse {
                model: parsed.model,
                content,
                calls,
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
        let mut events = Vec::new();
        for choice in parsed.choices {
            if let Some(content) = choice.delta.content.filter(|text| !text.is_empty()) {
                events.push(Ok(ChatEvent::Delta { content }));
            }
            for call in choice.delta.tool_calls {
                events.push(Ok(ChatEvent::ToolCallDelta {
                    index: call.index,
                    id: call.id,
                    name: call
                        .function
                        .as_ref()
                        .and_then(|function| function.name.clone()),
                    arguments_delta: call
                        .function
                        .and_then(|function| function.arguments)
                        .unwrap_or_default(),
                }));
            }
        }
        events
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<MistralTool>,
}

impl MistralChatRequest {
    fn new(req: ChatRequest, stream: bool) -> Self {
        Self {
            model: req.model,
            messages: req.messages.into_iter().map(MistralMessage::from).collect(),
            max_tokens: req.max_tokens,
            stream,
            tools: req.tools.into_iter().map(MistralTool::from).collect(),
        }
    }
}

/// A tool as the request declares it: a function with a JSON schema.
#[derive(Debug, Serialize)]
struct MistralTool {
    #[serde(rename = "type")]
    kind: &'static str,
    function: MistralToolSpec,
}

impl From<ChatTool> for MistralTool {
    fn from(tool: ChatTool) -> Self {
        Self {
            kind: FUNCTION_KIND,
            function: MistralToolSpec {
                name: tool.name,
                description: tool.description,
                parameters: tool.input_schema,
            },
        }
    }
}

#[derive(Debug, Serialize)]
struct MistralToolSpec {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct MistralMessage {
    role: String,
    content: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_calls: Vec<MistralToolCall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
}

impl From<ChatMessage> for MistralMessage {
    fn from(message: ChatMessage) -> Self {
        Self {
            role: message.role,
            content: message.content,
            tool_calls: message
                .tool_calls
                .into_iter()
                .map(MistralToolCall::from)
                .collect(),
            tool_call_id: message.tool_call_id,
        }
    }
}

const FUNCTION_KIND: &str = "function";

fn function_kind() -> String {
    FUNCTION_KIND.to_string()
}

/// One call, both ways: what the request sends and what the provider answers.
/// `arguments` is a JSON string on the wire, structured in the transcript.
#[derive(Debug, Serialize, Deserialize)]
struct MistralToolCall {
    id: String,
    #[serde(rename = "type", default = "function_kind")]
    kind: String,
    function: MistralCallFunction,
}

impl From<ChatToolCall> for MistralToolCall {
    fn from(call: ChatToolCall) -> Self {
        Self {
            id: call.id,
            kind: function_kind(),
            function: MistralCallFunction {
                name: call.name,
                arguments: call.arguments,
            },
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct MistralCallFunction {
    name: String,
    arguments: String,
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

impl MistralChoice {
    /// The text and the calls of one answer, in the neutral shape.
    fn into_parts(self) -> (String, Vec<ChatToolCall>) {
        let calls = self
            .message
            .tool_calls
            .into_iter()
            .map(|call| ChatToolCall {
                id: call.id,
                name: call.function.name,
                arguments: call.function.arguments,
            })
            .collect();
        (self.message.content.unwrap_or_default(), calls)
    }
}

#[derive(Debug, Deserialize)]
struct MistralReplyMessage {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<MistralToolCall>,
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
    #[serde(default)]
    tool_calls: Vec<MistralDeltaToolCall>,
}

/// A fragment of one call: the name arrives on the first fragment, the arguments
/// are split across the following ones.
#[derive(Debug, Deserialize)]
struct MistralDeltaToolCall {
    #[serde(default)]
    index: u32,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    function: Option<MistralDeltaFunction>,
}

#[derive(Debug, Deserialize)]
struct MistralDeltaFunction {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};
    use serde_json::json;
    use shared::model::ChatStreamBuilder;
    use shared::projection::{project, SessionPrompt};
    use shared::tool::ToolResult;
    use shared::transcript::{Entry, Transcript};
    use uuid::Uuid;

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
    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(seconds, 0).unwrap()
    }

    fn sse(chunk: &serde_json::Value) -> Vec<u8> {
        format!("data: {chunk}\n\n").into_bytes()
    }

    fn two_call_transcript() -> Transcript {
        let mut transcript = Transcript::new();
        transcript.entries.push(Entry::User {
            id: Uuid::new_v4(),
            at: at(0),
            text: "which service is down?".to_string(),
        });
        transcript.entries.push(Entry::Assistant {
            id: Uuid::new_v4(),
            at: at(1),
            text: "Let me look.".to_string(),
            calls: vec![
                shared::transcript::ToolCall {
                    id: "call_a".to_string(),
                    name: "lookup".to_string(),
                    args: json!({ "path": "docs" }),
                },
                shared::transcript::ToolCall {
                    id: "call_b".to_string(),
                    name: "question".to_string(),
                    args: json!({ "question": "prod?" }),
                },
            ],
        });
        transcript
            .record_result("call_a", ToolResult::ok("the docs"), Uuid::new_v4(), at(2))
            .unwrap();
        transcript
            .record_result("call_b", ToolResult::ok("prod"), Uuid::new_v4(), at(3))
            .unwrap();
        transcript
    }

    fn two_call_prompt() -> SessionPrompt<'static> {
        SessionPrompt {
            instructions: Box::leak(
                shared::projection::frozen_instructions(
                    Uuid::parse_str("01a28484-1e3a-767e-a0bc-3e36805d9179").expect("an agent id"),
                    "poet",
                    "You watch the deployments.",
                )
                .into_boxed_str(),
            ),
            destination: Some("#infra"),
            model: "mistral-large-latest",
            max_tokens: 512,
            tools: vec![shared::model::ChatTool {
                name: "lookup".to_string(),
                description: "Read a thread.".to_string(),
                input_schema: json!({ "type": "object" }),
            }],
        }
    }

    #[test]
    fn a_two_call_transcript_serializes_into_the_expected_body() {
        let prompt = two_call_prompt();
        let mut request = project(&two_call_transcript(), &prompt);
        let system = request.messages[0].content.clone();
        request.max_tokens = 512;
        let body = serde_json::to_value(MistralChatRequest::new(request, true)).unwrap();
        assert_eq!(
            body,
            json!({
                "model": "mistral-large-latest",
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": "which service is down?" },
                    {
                        "role": "assistant",
                        "content": "Let me look.",
                        "tool_calls": [
                            {
                                "id": "call_a",
                                "type": "function",
                                "function": { "name": "lookup", "arguments": "{\"path\":\"docs\"}" }
                            },
                            {
                                "id": "call_b",
                                "type": "function",
                                "function": { "name": "question", "arguments": "{\"question\":\"prod?\"}" }
                            }
                        ]
                    },
                    { "role": "tool", "content": "the docs", "tool_call_id": "call_a" },
                    { "role": "tool", "content": "prod", "tool_call_id": "call_b" }
                ],
                "max_tokens": 512,
                "stream": true,
                "tools": [
                    {
                        "type": "function",
                        "function": {
                            "name": "lookup",
                            "description": "Read a thread.",
                            "parameters": { "type": "object" }
                        }
                    }
                ]
            })
        );
    }

    #[test]
    fn a_request_without_tools_carries_no_tools_field() {
        let request = ChatRequest {
            model: "mistral-small-latest".to_string(),
            messages: vec![ChatMessage::user("hi")],
            max_tokens: 16,
            tools: Vec::new(),
        };
        let body = serde_json::to_value(MistralChatRequest::new(request, false)).unwrap();
        assert!(body.get("tools").is_none());
        assert_eq!(body["stream"], false);
    }

    #[test]
    fn tool_call_frames_accumulate_into_one_call() {
        let mut decoder = SseDecoder::new();
        let first = decoder.feed(&sse(&json!({
            "model": "mistral-large-latest",
            "choices": [{ "delta": { "tool_calls": [{
                "index": 0,
                "id": "call_a",
                "function": { "name": "lookup", "arguments": "{\"path\":" }
            }] } }]
        })));
        let second = decoder.feed(&sse(&json!({
            "choices": [{ "delta": { "tool_calls": [{
                "index": 0,
                "function": { "arguments": "\"docs\"}" }
            }] } }]
        })));
        let mut builder = ChatStreamBuilder::new();
        for event in first.iter().chain(second.iter()) {
            match event {
                Ok(event) => builder.push(event),
                Err(e) => panic!("unexpected provider error: {e}"),
            }
        }
        let resp = builder.finish("mistral-large-latest", 12);
        assert_eq!(resp.calls.len(), 1);
        assert_eq!(resp.calls[0].id, "call_a");
        assert_eq!(resp.calls[0].name, "lookup");
        assert_eq!(resp.calls[0].arguments, "{\"path\":\"docs\"}");
    }

    #[test]
    fn a_frame_holding_text_and_calls_yields_both() {
        let mut decoder = SseDecoder::new();
        let events = decoder.feed(&sse(&json!({
            "choices": [{ "delta": {
                "content": "Let me look.",
                "tool_calls": [{ "index": 0, "id": "call_a", "function": { "name": "lookup", "arguments": "{}" } }]
            } }]
        })));
        assert_eq!(delta_of(&events), "Let me look.");
        assert!(matches!(
            events.last(),
            Some(Ok(ChatEvent::ToolCallDelta { index: 0, .. }))
        ));
    }

    #[test]
    fn a_blocking_answer_maps_its_tool_calls() {
        let parsed: MistralChatResponse = serde_json::from_value(json!({
            "model": "mistral-large-latest",
            "usage": { "prompt_tokens": 1, "completion_tokens": 2, "total_tokens": 3 },
            "choices": [{ "message": {
                "content": null,
                "tool_calls": [{
                    "id": "call_a",
                    "type": "function",
                    "function": { "name": "lookup", "arguments": "{}" }
                }]
            } }]
        }))
        .unwrap();
        let (content, calls) = parsed.choices.into_iter().next().unwrap().into_parts();
        assert_eq!(content, "");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "call_a");
        assert_eq!(calls[0].name, "lookup");
        assert_eq!(calls[0].arguments, "{}");
    }
}
