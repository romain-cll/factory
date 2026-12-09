//! HTTP client for the Factory API (Axum). The desktop never talks to Postgres directly:
//! the API is the only way to get a database connection.

use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{de::DeserializeOwned, Serialize};

use shared::{
    error::{codes, AppError, AppResult},
    jwt,
    model::{ChatResponse, ModelCallRequest},
    types::{
        Agent, Channel, CreateAgent, CreateMessage, CreateRun, CreateSecret, HealthResponse,
        Message, ProviderInfo, RefreshRequest, RefreshResponse, RequestCode, RequestCodeResponse,
        Run, RunResponse, SecretMeta, UsernameAvailability, VerifyCode, VerifyCodeResponse,
    },
};
use uuid::Uuid;

/// Margin before JWT expiration triggering a proactive refresh (the JWT lasts 15 min).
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
    session_dead: Arc<RwLock<bool>>,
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
            session_dead: Arc::new(RwLock::new(false)),
        }
    }

    pub fn set_session(&mut self, access_token: Option<String>, refresh_token: Option<String>) {
        let exp = access_token.as_deref().and_then(jwt::decode_exp);
        if let Ok(mut dead) = self.session_dead.write() {
            *dead = false;
        }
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

    pub fn access_token(&self) -> Option<String> {
        self.current_token()
    }

    /// True once the server rejected the refresh token: the session is over and
    /// the UI must go back to the login screen.
    pub fn session_dead(&self) -> bool {
        self.session_dead.read().is_ok_and(|dead| *dead)
    }

    fn mark_session_dead(&self) {
        if let Ok(mut dead) = self.session_dead.write() {
            *dead = true;
        }
        if let Ok(mut guard) = self.token.write() {
            *guard = None;
        }
        if let Ok(mut guard) = self.token_exp.write() {
            *guard = None;
        }
        if let Ok(mut guard) = self.refresh_token.write() {
            *guard = None;
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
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

    /// Proactive refresh with single-flight: if the token expires soon, a single
    /// task performs the POST /auth/refresh (the others wait on the lock, then see
    /// that the token is fresh thanks to the double-check).
    pub(crate) async fn ensure_fresh_token(&self) -> AppResult<()> {
        if !self.token_expiring_soon() {
            return Ok(());
        }
        let _guard = self.refresh_lock.lock().await;
        if !self.token_expiring_soon() {
            return Ok(());
        }
        self.refresh_access().await
    }

    /// Forced refresh (safety net on 401): same, but without the prior check.
    async fn force_refresh(&self) -> AppResult<()> {
        let _guard = self.refresh_lock.lock().await;
        self.refresh_access().await
    }

    /// Exchanges the refresh token for a new access token (session restored at app
    /// startup, or after JWT expiration).
    pub async fn refresh_access(&self) -> AppResult<()> {
        let refresh_token = self
            .refresh_token
            .read()
            .ok()
            .and_then(|guard| guard.clone())
            .ok_or_else(|| AppError::Unauthorized("no refresh token".to_string()))?;
        let result: AppResult<RefreshResponse> = self
            .post_public("/auth/refresh", &RefreshRequest { refresh_token })
            .await;
        let resp = match result {
            Ok(resp) => resp,
            Err(e) => {
                if e.code() == codes::REFRESH_INVALID {
                    self.mark_session_dead();
                }
                return Err(e);
            }
        };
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

    pub async fn verify_code(
        &self,
        email: &str,
        code: &str,
        unique_username: Option<&str>,
    ) -> AppResult<VerifyCodeResponse> {
        let payload = VerifyCode {
            email: email.to_string(),
            code: code.to_string(),
            unique_username: unique_username.map(str::to_string),
            platform: "desktop".to_string(),
            public_key: format!("desktop-{}", uuid::Uuid::new_v4()),
            push_token: None,
        };
        self.post_json("/auth/verify-code", &payload).await
    }

    pub async fn username_available(
        &self,
        unique_username: &str,
    ) -> AppResult<UsernameAvailability> {
        let resp = self
            .http
            .get(format!("{}/auth/username-available", self.base_url))
            .query(&[("unique_username", unique_username)])
            .send()
            .await
            .map_err(AppError::Http)?;
        Self::parse(resp).await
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

    pub async fn list_channels(&self) -> AppResult<Vec<Channel>> {
        self.get_json("/api/v1/channels").await
    }

    pub async fn list_messages(&self, channel_id: Uuid) -> AppResult<Vec<Message>> {
        self.get_json(&format!("/api/v1/channels/{channel_id}/messages"))
            .await
    }

    pub async fn post_message(&self, channel_id: Uuid, body: &str) -> AppResult<Message> {
        self.post_json(
            &format!("/api/v1/channels/{channel_id}/messages"),
            &CreateMessage {
                body: body.to_string(),
                thread_root_id: None,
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

    pub async fn list_agents(&self) -> AppResult<Vec<Agent>> {
        self.get_json("/api/v1/agents").await
    }

    pub async fn create_agent(&self, name: &str, mission: &str) -> AppResult<Agent> {
        self.post_json(
            "/api/v1/agents",
            &CreateAgent {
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

    /// Proactive refresh before sending (silent), then send with the current bearer.
    /// Safety net: on a 401 (token expired despite the margin), forced refresh
    /// then replay the request exactly once.
    async fn send_json<R, F>(&self, build: F) -> AppResult<R>
    where
        R: DeserializeOwned,
        F: Fn() -> reqwest::RequestBuilder,
    {
        if self.current_token().is_some() {
            if let Err(e) = self.ensure_fresh_token().await {
                if self.session_dead() {
                    return Err(e);
                }
                tracing::warn!(
                    error = %e,
                    "proactive refresh failed, sending the request with the old token"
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
                .map_err(|e| AppError::Internal(format!("204 response not deserializable: {e}")));
        }
        resp.json::<R>().await.map_err(AppError::Http)
    }
}

/// Parses the API wire error `{"error": {"code": ..., "detail": ...}}` into a coded
/// `AppError` (the screen translates `code` via `text::errors::*`, `detail` is the
/// English fallback). Falls back to a class code by HTTP status when absent.
fn http_error(status: u16, body: &str) -> AppError {
    #[derive(serde::Deserialize)]
    struct Wire {
        error: WireError,
    }
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum WireError {
        Coded {
            code: Option<String>,
            detail: Option<String>,
        },
        Plain(String),
    }

    let parsed = serde_json::from_str::<Wire>(body).ok();
    let (code, detail) = match parsed {
        Some(Wire {
            error: WireError::Coded { code, detail },
        }) => (
            code.unwrap_or_else(|| class_code(status).to_string()),
            detail.unwrap_or_else(|| body.to_string()),
        ),
        Some(Wire {
            error: WireError::Plain(msg),
        }) => (class_code(status).to_string(), msg),
        None => (class_code(status).to_string(), body.to_string()),
    };
    AppError::coded_owned(code, status, detail)
}

/// Class-level fallback code for an HTTP status.
fn class_code(status: u16) -> &'static str {
    match status {
        401 => shared::error::codes::UNAUTHORIZED,
        403 => shared::error::codes::FORBIDDEN,
        404 => shared::error::codes::NOT_FOUND,
        422 => shared::error::codes::VALIDATION,
        _ => shared::error::codes::INTERNAL,
    }
}
