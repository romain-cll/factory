//! Client HTTP vers l'API Factory (Axum). Le desktop ne parle jamais à Postgres directement :
//! l'API est le seul moyen d'obtenir une connexion à la base.

use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{de::DeserializeOwned, Serialize};

use shared::{
    error::{AppError, AppResult},
    jwt,
    model::{ChatResponse, ModelCallRequest},
    types::{
        Agent, CreateAgent, CreateGroup, CreateRun, CreateSecret, Group, HealthResponse,
        ProviderInfo, RefreshRequest, RefreshResponse, RequestCode, RequestCodeResponse, Run,
        RunResponse, SecretMeta, VerifyCode, VerifyCodeResponse,
    },
};
use uuid::Uuid;

/// Marge avant expiration du JWT déclenchçant un refresh proactif (le JWT dure 15 min).
const REFRESH_MARGIN_SECS: i64 = 120;

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs().cast_signed())
}

#[derive(Clone)]
pub struct ApiClient {
    base_url: String,
    http: reqwest::Client,
    token: Arc<RwLock<Option<String>>>,
    token_exp: Arc<RwLock<Option<i64>>>,
    refresh_token: Arc<RwLock<Option<String>>>,
    refresh_lock: Arc<tokio::sync::Mutex<()>>,
}

impl ApiClient {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http: reqwest::Client::new(),
            token: Arc::new(RwLock::new(None)),
            token_exp: Arc::new(RwLock::new(None)),
            refresh_token: Arc::new(RwLock::new(None)),
            refresh_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn set_session(&mut self, access_token: Option<String>, refresh_token: Option<String>) {
        let exp = access_token.as_deref().and_then(jwt::decode_exp);
        if let Ok(mut guard) = self.token.write() {
            *guard = access_token;
        }
        if let Ok(mut guard) = self.token_exp.write() {
            *guard = exp;
        }
        if let Ok(mut guard) = self.refresh_token.write() {
            *guard = refresh_token;
        }
    }

    fn current_token(&self) -> Option<String> {
        self.token.read().ok().and_then(|guard| guard.clone())
    }

    fn token_expiring_soon(&self) -> bool {
        match self.token_exp.read().ok().and_then(|guard| *guard) {
            Some(exp) => now_secs() >= exp - REFRESH_MARGIN_SECS,
            None => false,
        }
    }

    fn authed(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self.current_token() {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }

    /// Refresh proactif avec single-flight : si le token expire bientôt, une seule
    /// tâche fait le POST /auth/refresh (les autres attendent le lock puis constatent
    /// que le token est frais grâce au double-check).
    async fn ensure_fresh_token(&self) -> AppResult<()> {
        if !self.token_expiring_soon() {
            return Ok(());
        }
        let _guard = self.refresh_lock.lock().await;
        if !self.token_expiring_soon() {
            return Ok(());
        }
        self.refresh_access().await
    }

    /// Refresh forcé (filet de sécurité sur 401) : idem mais sans le check préalable.
    async fn force_refresh(&self) -> AppResult<()> {
        let _guard = self.refresh_lock.lock().await;
        self.refresh_access().await
    }

    /// Échange le refresh token contre un nouvel access token (session restaurée
    /// au démarrage de l'app, ou après expiration du JWT).
    pub async fn refresh_access(&self) -> AppResult<()> {
        let refresh_token = self
            .refresh_token
            .read()
            .ok()
            .and_then(|guard| guard.clone())
            .ok_or_else(|| AppError::Unauthorized("pas de refresh token".to_string()))?;
        let resp: RefreshResponse = self
            .post_public("/auth/refresh", &RefreshRequest { refresh_token })
            .await?;
        let exp = jwt::decode_exp(&resp.access_token);
        if let Ok(mut guard) = self.token.write() {
            *guard = Some(resp.access_token);
        }
        if let Ok(mut guard) = self.token_exp.write() {
            *guard = exp;
        }
        Ok(())
    }

    pub async fn health(&self) -> AppResult<HealthResponse> {
        self.get_json("/health").await
    }

    pub async fn request_code(&self, email: &str) -> AppResult<RequestCodeResponse> {
        self.post_json(
            "/auth/request-code",
            &RequestCode {
                email: email.to_string(),
            },
        )
        .await
    }

    pub async fn verify_code(&self, email: &str, code: &str) -> AppResult<VerifyCodeResponse> {
        let payload = VerifyCode {
            email: email.to_string(),
            code: code.to_string(),
            platform: "desktop".to_string(),
            public_key: format!("desktop-{}", uuid::Uuid::new_v4()),
            push_token: None,
        };
        self.post_json("/auth/verify-code", &payload).await
    }

    pub async fn list_secrets(&self) -> AppResult<Vec<SecretMeta>> {
        self.get_json("/api/v1/secrets").await
    }

    pub async fn create_secret(
        &self,
        name: &str,
        value: &str,
        provider: &str,
    ) -> AppResult<SecretMeta> {
        self.post_json(
            "/api/v1/secrets",
            &CreateSecret {
                name: name.to_string(),
                value: value.to_string(),
                provider: provider.to_string(),
            },
        )
        .await
    }

    pub async fn list_providers(&self) -> AppResult<Vec<ProviderInfo>> {
        self.get_json("/api/v1/providers").await
    }

    pub async fn call_model(
        &self,
        key: Uuid,
        prompt: &str,
        model: Option<&str>,
    ) -> AppResult<ChatResponse> {
        self.post_json(
            "/api/v1/model/call",
            &ModelCallRequest {
                key,
                model: model.map(str::to_string),
                prompt: prompt.to_string(),
            },
        )
        .await
    }

    pub async fn list_groups(&self) -> AppResult<Vec<Group>> {
        self.get_json("/api/v1/groups").await
    }

    pub async fn create_group(&self, name: &str) -> AppResult<Group> {
        self.post_json(
            "/api/v1/groups",
            &CreateGroup {
                name: name.to_string(),
                visibility: "shared".to_string(),
            },
        )
        .await
    }

    pub async fn list_agents(&self) -> AppResult<Vec<Agent>> {
        self.get_json("/api/v1/agents").await
    }

    pub async fn create_agent(
        &self,
        group_id: Uuid,
        name: &str,
        mission: &str,
    ) -> AppResult<Agent> {
        self.post_json(
            "/api/v1/agents",
            &CreateAgent {
                group_id,
                name: name.to_string(),
                mission: mission.to_string(),
                model: None,
                fallback_model: None,
            },
        )
        .await
    }

    pub async fn create_run(
        &self,
        agent_id: Uuid,
        key: Uuid,
        input: &str,
    ) -> AppResult<RunResponse> {
        self.post_json(
            &format!("/api/v1/agents/{agent_id}/runs"),
            &CreateRun {
                key,
                input: input.to_string(),
            },
        )
        .await
    }

    pub async fn list_runs(&self) -> AppResult<Vec<Run>> {
        self.get_json("/api/v1/runs").await
    }

    pub async fn delete_secret(&self, id: Uuid) -> AppResult<()> {
        let url = format!("{}/api/v1/secrets/{id}", self.base_url);
        self.send_json(move || self.http.delete(url.clone())).await
    }

    async fn get_json<R: DeserializeOwned>(&self, path: &str) -> AppResult<R> {
        let url = format!("{}{}", self.base_url, path);
        self.send_json(move || self.http.get(url.clone())).await
    }

    async fn post_json<B: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> AppResult<R> {
        let url = format!("{}{}", self.base_url, path);
        self.send_json(move || self.http.post(url.clone()).json(body))
            .await
    }

    async fn post_public<B: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> AppResult<R> {
        let req = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .json(body);
        let resp = req.send().await.map_err(AppError::Http)?;
        Self::parse(resp).await
    }

    /// Refresh proactif avant l'envoi (silencieux), puis envoi avec le bearer courant.
    /// Filet de sécurité : sur un 401 (token expiré malgré la marge), refresh forcé
    /// puis rejoue la requête une seule fois.
    async fn send_json<R, F>(&self, build: F) -> AppResult<R>
    where
        R: DeserializeOwned,
        F: Fn() -> reqwest::RequestBuilder,
    {
        if self.current_token().is_some() {
            if let Err(e) = self.ensure_fresh_token().await {
                tracing::warn!(
                    error = %e,
                    "refresh proactif échoué, la requête part avec l'ancien token"
                );
            }
        }
        let resp = self.authed(build()).send().await.map_err(AppError::Http)?;
        if resp.status() == reqwest::StatusCode::UNAUTHORIZED && self.current_token().is_some() {
            self.force_refresh().await?;
            let resp = self.authed(build()).send().await.map_err(AppError::Http)?;
            return Self::parse(resp).await;
        }
        Self::parse(resp).await
    }

    async fn parse<R: DeserializeOwned>(resp: reqwest::Response) -> AppResult<R> {
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(http_error(status.as_u16(), &body));
        }
        if status == reqwest::StatusCode::NO_CONTENT {
            return serde_json::from_str("null")
                .map_err(|e| AppError::Internal(format!("réponse 204 non désérialisable: {e}")));
        }
        resp.json::<R>().await.map_err(AppError::Http)
    }
}

fn http_error(status: u16, body: &str) -> AppError {
    let message = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
        .unwrap_or_else(|| body.to_string());
    match status {
        401 => AppError::Unauthorized(message),
        403 => AppError::Forbidden(message),
        404 => AppError::NotFound(message),
        422 => AppError::Validation(message),
        _ => AppError::Internal(format!("HTTP {status}: {message}")),
    }
}
