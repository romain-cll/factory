//! Model gateway: a registry of providers behind the `ModelProvider`
//! trait. Every LLM call goes through `Gateway::chat_for_key` — no code
//! outside this module may call a provider directly (xtask rule
//! `provider_isolation`). The API key is referenced by the `id` of its
//! `secrets` row (which carries the `provider`), decrypted here, never client-side.

mod mistral;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use futures_util::stream::{self, Stream};
use futures_util::StreamExt;
use sqlx::PgPool;
use uuid::Uuid;

use shared::crypto::{self, MasterKey};
use shared::error::{AppError, AppResult, ErrorCode};
use shared::model::{
    ChatEvent, ChatMessage, ChatRequest, ChatResponse, ChatTool, DEFAULT_MAX_TOKENS,
};
use shared::types::ProviderInfo;

/// HTTP client of a provider. Re-exported so a module that implements the trait
/// never names `reqwest` itself: the gateway owns the HTTP stack, and the
/// `provider_isolation` rule enforces it.
pub use reqwest::Client as HttpClient;

/// Capabilities of a provider. The trait method name carries the use case
/// (`chat`, tomorrow `image`, `audio`…): adding a capability = adding a
/// variant here + a method on the trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Chat,
}

impl Capability {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Capability::Chat => "chat",
        }
    }
}

/// Contract of a model provider. DTOs are neutral (`shared::model`);
/// each provider maps them to its own API format. Providers are process-wide
/// singletons built at startup, hence `'static`: a streamed turn outlives the
/// call that created it.
pub trait ModelProvider: Send + Sync + 'static {
    /// Stable identifier, e.g. `mistral`. This is the value of `secrets.provider`.
    fn id(&self) -> &'static str;
    /// Display name.
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> &'static [Capability];
    /// Model catalog (no prices: check the provider's official pricing page).
    fn models(&self) -> &'static [&'static str];
    /// One chat turn. `api_key` is the decrypted value of the secret.
    fn chat<'a>(
        &'a self,
        http: &'a HttpClient,
        api_key: &'a str,
        req: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'a>>;
    /// Same turn, streamed: text deltas, then a single `Done` carrying the usage.
    /// The default implementation falls back to [`ModelProvider::chat`], so a
    /// provider without a streaming API still streams — as one chunk. The
    /// returned stream owns the client and the key, hence `'static`: callers
    /// keep a stream that outlives the call that created it.
    fn chat_stream(
        self: Arc<Self>,
        http: HttpClient,
        api_key: String,
        req: ChatRequest,
    ) -> Pin<Box<dyn Stream<Item = AppResult<ChatEvent>> + Send + 'static>> {
        let turn = async move { self.chat(&http, &api_key, req).await };
        one_chunk_stream(Box::pin(turn))
    }
}

/// The one-chunk fallback stream of [`ModelProvider::chat_stream`], factored
/// out so a provider that overrides `chat_stream` (a test double) can delegate
/// to the default behavior instead of duplicating it. Takes the pending turn
/// rather than the provider, so no `Self: Sized` bound is needed.
pub(crate) fn one_chunk_stream(
    turn: Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'static>>,
) -> Pin<Box<dyn Stream<Item = AppResult<ChatEvent>> + Send + 'static>> {
    Box::pin(
        stream::once(turn).flat_map(|result: AppResult<ChatResponse>| {
            let events: Vec<AppResult<ChatEvent>> = match result {
                Ok(resp) => {
                    let mut events = vec![Ok(ChatEvent::Delta {
                        content: resp.content.clone(),
                    })];
                    for (index, call) in resp.calls.iter().enumerate() {
                        events.push(Ok(ChatEvent::ToolCallDelta {
                            index: u32::try_from(index).unwrap_or(u32::MAX),
                            id: Some(call.id.clone()),
                            name: Some(call.name.clone()),
                            arguments_delta: call.arguments.clone(),
                        }));
                    }
                    events.push(Ok(ChatEvent::Done {
                        model: resp.model,
                        usage: shared::model::ChatUsage {
                            prompt_tokens: resp.prompt_tokens,
                            completion_tokens: resp.completion_tokens,
                            total_tokens: resp.total_tokens,
                        },
                    }));
                    events
                }
                Err(e) => vec![Err(e)],
            };
            stream::iter(events)
        }),
    )
}

/// What one turn sends: the text the projection built, the tools the registry
/// offers, and the model the settings asked for (`None` = the provider default).
pub struct Turn {
    pub model: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ChatTool>,
}

/// Result of a call via a stored key: the response + the provider actually
/// used (carried by the `secrets` row), for the `events` log.
pub struct ResolvedCall {
    pub provider: String,
    pub response: ChatResponse,
}

/// Same as [`ResolvedCall`], for a streamed turn: the chunks plus the provider
/// and the model, resolved once before the stream starts.
pub struct ResolvedStream {
    pub provider: String,
    pub model: String,
    pub stream: Pin<Box<dyn Stream<Item = AppResult<ChatEvent>> + Send + 'static>>,
}

/// A stored key resolved to the provider that owns it: the only place where a
/// `secrets` row becomes a decryptable API key.
struct ResolvedKey {
    provider: Arc<dyn ModelProvider>,
    provider_id: String,
    api_key: String,
    model: String,
}

/// Milliseconds elapsed since `started`, saturating instead of overflowing.
pub(crate) fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Provider registry + single entry point for LLM calls.
#[derive(Clone)]
pub struct Gateway {
    http: reqwest::Client,
    providers: HashMap<&'static str, Arc<dyn ModelProvider>>,
}

impl Gateway {
    #[must_use]
    pub fn new() -> Self {
        let mut providers: HashMap<&'static str, Arc<dyn ModelProvider>> = HashMap::new();
        let mistral: Arc<dyn ModelProvider> = Arc::new(mistral::MistralProvider);
        providers.insert(mistral.id(), mistral);
        Self {
            http: reqwest::Client::new(),
            providers,
        }
    }

    /// Catalog exposed by GET /api/v1/providers (client dropdown).
    #[must_use]
    pub fn list(&self) -> Vec<ProviderInfo> {
        let mut out: Vec<ProviderInfo> = self
            .providers
            .values()
            .map(|p| ProviderInfo {
                id: p.id().to_string(),
                name: p.name().to_string(),
                capabilities: p
                    .capabilities()
                    .iter()
                    .map(|c| c.as_str().to_string())
                    .collect(),
                models: p.models().iter().map(ToString::to_string).collect(),
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    pub fn provider(&self, id: &str) -> AppResult<Arc<dyn ModelProvider>> {
        self.providers.get(id).cloned().ok_or_else(|| {
            AppError::coded(
                ErrorCode::ProviderUnknown,
                422,
                format!(
                    "unknown provider \"{id}\" (catalog: {})",
                    self.list()
                        .iter()
                        .map(|p| p.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        })
    }

    /// Chat call via a stored key: reads the `secrets` row by its `id`,
    /// gets its `provider`, decrypts the API key, routes to the provider.
    pub async fn chat_for_key(
        &self,
        pool: &PgPool,
        master_key: &MasterKey,
        tenant_id: Uuid,
        key_id: Uuid,
        turn: Turn,
    ) -> AppResult<ResolvedCall> {
        let key = self
            .resolve_key(pool, master_key, tenant_id, key_id, turn.model)
            .await?;
        let req = ChatRequest {
            model: key.model,
            messages: turn.messages,
            max_tokens: DEFAULT_MAX_TOKENS,
            tools: turn.tools,
        };
        let response = key.provider.chat(&self.http, &key.api_key, req).await?;
        Ok(ResolvedCall {
            provider: key.provider_id,
            response,
        })
    }

    /// Same resolution as [`Gateway::chat_for_key`], streamed. The stream owns
    /// the decrypted key, so the caller keeps it after this function returns.
    pub async fn stream_for_key(
        &self,
        pool: &PgPool,
        master_key: &MasterKey,
        tenant_id: Uuid,
        key_id: Uuid,
        turn: Turn,
    ) -> AppResult<ResolvedStream> {
        let key = self
            .resolve_key(pool, master_key, tenant_id, key_id, turn.model)
            .await?;
        let req = ChatRequest {
            model: key.model.clone(),
            messages: turn.messages,
            max_tokens: DEFAULT_MAX_TOKENS,
            tools: turn.tools,
        };
        let stream = key
            .provider
            .chat_stream(self.http.clone(), key.api_key, req);
        Ok(ResolvedStream {
            provider: key.provider_id,
            model: key.model,
            stream,
        })
    }

    async fn resolve_key(
        &self,
        pool: &PgPool,
        master_key: &MasterKey,
        tenant_id: Uuid,
        key_id: Uuid,
        model: Option<String>,
    ) -> AppResult<ResolvedKey> {
        let row = sqlx::query!(
            r#"SELECT provider, ciphertext FROM secrets
               WHERE tenant_id = $1 AND id = $2"#,
            tenant_id,
            key_id
        )
        .fetch_optional(pool)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| {
            AppError::coded(
                ErrorCode::SecretNotFound,
                404,
                format!("key {key_id} not found"),
            )
        })?;

        let provider = self.provider(&row.provider)?;
        let api_key = String::from_utf8(crypto::decrypt(&row.ciphertext, master_key)?)
            .map_err(|_| AppError::Crypto("the stored key is not valid UTF-8".into()))?;

        let model = match model {
            Some(m) => {
                if provider.models().contains(&m.as_str()) {
                    m
                } else {
                    return Err(AppError::Validation(format!(
                        "unknown model \"{m}\" for provider \"{}\" (catalog: {})",
                        row.provider,
                        provider.models().join(", ")
                    )));
                }
            }
            None => provider.models()[0].to_string(),
        };

        Ok(ResolvedKey {
            provider,
            provider_id: row.provider,
            api_key,
            model,
        })
    }
}

#[cfg(test)]
impl Gateway {
    /// Registry with the given providers, so a test can run a session without a
    /// network call.
    #[must_use]
    pub fn with_providers(providers: Vec<Arc<dyn ModelProvider>>) -> Self {
        let mut registry: HashMap<&'static str, Arc<dyn ModelProvider>> = HashMap::new();
        for provider in providers {
            registry.insert(provider.id(), provider);
        }
        Self {
            http: reqwest::Client::new(),
            providers: registry,
        }
    }
}

impl Default for Gateway {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;
    use shared::model::ChatMessage;

    struct FakeProvider;

    impl ModelProvider for FakeProvider {
        fn id(&self) -> &'static str {
            "fake"
        }
        fn name(&self) -> &'static str {
            "Fake"
        }
        fn capabilities(&self) -> &'static [Capability] {
            &[Capability::Chat]
        }
        fn models(&self) -> &'static [&'static str] {
            &["fake-1"]
        }
        fn chat<'a>(
            &'a self,
            _http: &'a reqwest::Client,
            _api_key: &'a str,
            req: ChatRequest,
        ) -> Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'a>> {
            Box::pin(async move {
                Ok(ChatResponse {
                    model: req.model,
                    content: "ok".to_string(),
                    calls: Vec::new(),
                    prompt_tokens: 1,
                    completion_tokens: 1,
                    total_tokens: 2,
                    cost_eur: None,
                    latency_ms: 1,
                })
            })
        }
    }

    fn gateway_with_fake() -> Gateway {
        let mut providers: HashMap<&'static str, Arc<dyn ModelProvider>> = HashMap::new();
        let fake: Arc<dyn ModelProvider> = Arc::new(FakeProvider);
        providers.insert(fake.id(), fake);
        Gateway {
            http: reqwest::Client::new(),
            providers,
        }
    }

    #[test]
    fn provider_inconnu_est_rejete() {
        let gw = gateway_with_fake();
        assert!(gw.provider("anthropic").is_err());
        assert!(gw.provider("fake").is_ok());
    }

    #[test]
    fn catalogue_expose_capabilities_et_modeles_sans_prix() {
        let gw = gateway_with_fake();
        let list = gw.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "fake");
        assert_eq!(list[0].capabilities, vec!["chat".to_string()]);
        assert_eq!(list[0].models, vec!["fake-1".to_string()]);
        assert!(!serde_json::to_string(&list[0]).unwrap().contains("price"));
    }

    #[tokio::test]
    async fn chat_route_vers_le_bon_provider() {
        let gw = gateway_with_fake();
        let provider = gw.provider("fake").unwrap();
        let req = ChatRequest {
            model: "fake-1".to_string(),
            messages: vec![ChatMessage::user("hello")],
            max_tokens: 16,
            tools: Vec::new(),
        };
        let resp = provider.chat(&gw.http, "sk-test", req).await.unwrap();
        assert_eq!(resp.content, "ok");
        assert_eq!(resp.model, "fake-1");
    }

    #[tokio::test]
    async fn un_provider_sans_stream_emet_un_seul_bloc() {
        let provider: Arc<dyn ModelProvider> = Arc::new(FakeProvider);
        let req = ChatRequest {
            model: "fake-1".to_string(),
            messages: vec![ChatMessage::user("hello")],
            max_tokens: 16,
            tools: Vec::new(),
        };
        let events: Vec<AppResult<ChatEvent>> = provider
            .chat_stream(reqwest::Client::new(), "sk-test".to_string(), req)
            .collect()
            .await;
        assert_eq!(events.len(), 2);
        match (&events[0], &events[1]) {
            (Ok(ChatEvent::Delta { content }), Ok(ChatEvent::Done { model, usage })) => {
                assert_eq!(content, "ok");
                assert_eq!(model, "fake-1");
                assert_eq!(usage.total_tokens, 2);
            }
            other => panic!("unexpected chunks: {other:?}"),
        }
    }
}
