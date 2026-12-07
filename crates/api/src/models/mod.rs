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

use sqlx::PgPool;
use uuid::Uuid;

use shared::crypto::{self, MasterKey};
use shared::error::{codes, AppError, AppResult};
use shared::model::{ChatMessage, ChatRequest, ChatResponse, DEFAULT_MAX_TOKENS};
use shared::types::ProviderInfo;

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
/// each provider maps them to its own API format.
pub trait ModelProvider: Send + Sync {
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
        http: &'a reqwest::Client,
        api_key: &'a str,
        req: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'a>>;
}

/// Result of a call via a stored key: the response + the provider actually
/// used (carried by the `secrets` row), for the `events` log.
pub struct ResolvedCall {
    pub provider: String,
    pub response: ChatResponse,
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
                codes::PROVIDER_UNKNOWN,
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
        model: Option<String>,
        messages: Vec<ChatMessage>,
    ) -> AppResult<ResolvedCall> {
        let row = sqlx::query!(
            r#"SELECT provider, ciphertext FROM secrets
               WHERE tenant_id = $1 AND id = $2
                 AND group_id IS NULL AND agent_id IS NULL
                 AND workflow_id IS NULL AND step_key IS NULL"#,
            tenant_id,
            key_id
        )
        .fetch_optional(pool)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| {
            AppError::coded(
                codes::SECRET_NOT_FOUND,
                404,
                format!("key {key_id} not found"),
            )
        })?;

        let provider = self.provider(&row.provider)?;
        let api_key = String::from_utf8(crypto::decrypt(&row.ciphertext, master_key)?)
            .map_err(|_| AppError::Crypto("the stored key is not valid UTF-8".into()))?;

        let model_name = match model {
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

        let req = ChatRequest {
            model: model_name,
            messages,
            max_tokens: DEFAULT_MAX_TOKENS,
        };
        let response = provider.chat(&self.http, &api_key, req).await?;
        Ok(ResolvedCall {
            provider: row.provider,
            response,
        })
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
            messages: vec![ChatMessage {
                role: "user".to_string(),
                content: "hello".to_string(),
            }],
            max_tokens: 16,
        };
        let resp = provider.chat(&gw.http, "sk-test", req).await.unwrap();
        assert_eq!(resp.content, "ok");
        assert_eq!(resp.model, "fake-1");
    }
}
