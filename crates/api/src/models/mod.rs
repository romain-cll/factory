//! Passerelle modèles (gateway) : un registre de providers derrière le trait
//! `ModelProvider`. Tout appel LLM passe par `Gateway::chat_for_key` — aucun code
//! hors de ce module ne doit appeler un provider en direct (règle xtask
//! `provider_isolation`). La clé API est référencée par l'`id` de sa ligne
//! `secrets` (qui porte le `provider`), déchiffrée ici, jamais côté client.

mod mistral;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use sqlx::PgPool;
use uuid::Uuid;

use shared::crypto::{self, MasterKey};
use shared::error::{AppError, AppResult};
use shared::model::{ChatMessage, ChatRequest, ChatResponse, DEFAULT_MAX_TOKENS};
use shared::types::ProviderInfo;

/// Capacités d'un provider. Le nom de la méthode du trait porte l'utilité
/// (`chat`, demain `image`, `audio`…) : ajouter une capacité = ajouter une
/// variante ici + une méthode sur le trait.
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

/// Contrat d'un provider de modèles. Les DTOs sont neutres (`shared::model`) ;
/// chaque provider mappe vers son propre format d'API.
pub trait ModelProvider: Send + Sync {
    /// Identifiant stable, ex. `mistral`. C'est la valeur de `secrets.provider`.
    fn id(&self) -> &'static str;
    /// Nom affiché.
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> &'static [Capability];
    /// Catalogue des modèles (sans prix : les tarifs se consultent sur la page
    /// officielle du provider).
    fn models(&self) -> &'static [&'static str];
    /// Un tour de chat. `api_key` est la valeur déchiffrée du secret.
    fn chat<'a>(
        &'a self,
        http: &'a reqwest::Client,
        api_key: &'a str,
        req: ChatRequest,
    ) -> Pin<Box<dyn Future<Output = AppResult<ChatResponse>> + Send + 'a>>;
}

/// Résultat d'un appel via une clé enregistrée : la réponse + le provider effectivement
/// utilisé (porté par la ligne `secrets`), pour le journal `events`.
pub struct ResolvedCall {
    pub provider: String,
    pub response: ChatResponse,
}

/// Registre des providers + point d'entrée unique des appels LLM.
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

    /// Catalogue exposé par GET /api/v1/providers (liste déroulante du client).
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
            AppError::Validation(format!(
                "provider inconnu « {id} » (catalogue: {})",
                self.list()
                    .iter()
                    .map(|p| p.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
    }

    /// Appel chat via une clé enregistrée : lit la ligne `secrets` par son `id`,
    /// récupère son `provider`, déchiffre la clé API, route vers le provider.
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
        .ok_or_else(|| AppError::NotFound(format!("clé {key_id} introuvable")))?;

        let provider = self.provider(&row.provider)?;
        let api_key = String::from_utf8(crypto::decrypt(&row.ciphertext, master_key)?)
            .map_err(|_| AppError::Crypto("la clé enregistrée n'est pas de l'UTF-8".into()))?;

        let model_name = match model {
            Some(m) => {
                if provider.models().contains(&m.as_str()) {
                    m
                } else {
                    return Err(AppError::Validation(format!(
                        "modèle « {m} » inconnu pour le provider « {} » (catalogue: {})",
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
        assert!(!serde_json::to_string(&list[0]).unwrap().contains("prix"));
    }

    #[tokio::test]
    async fn chat_route_vers_le_bon_provider() {
        let gw = gateway_with_fake();
        let provider = gw.provider("fake").unwrap();
        let req = ChatRequest {
            model: "fake-1".to_string(),
            messages: vec![ChatMessage {
                role: "user".to_string(),
                content: "salut".to_string(),
            }],
            max_tokens: 16,
        };
        let resp = provider.chat(&gw.http, "sk-test", req).await.unwrap();
        assert_eq!(resp.content, "ok");
        assert_eq!(resp.model, "fake-1");
    }
}
