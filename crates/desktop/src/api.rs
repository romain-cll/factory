//! Client HTTP vers l'API Factory (Axum). Le desktop ne parle jamais à Postgres directement :
//! l'API est le seul moyen d'obtenir une connexion à la base.

use serde::{de::DeserializeOwned, Serialize};

use shared::{
    error::{AppError, AppResult},
    model::{ModelCallRequest, ModelCallResponse},
    types::{
        CreateSecret, HealthResponse, RequestCode, RequestCodeResponse, SecretMeta, VerifyCode,
        VerifyCodeResponse,
    },
};

#[derive(Clone)]
pub struct ApiClient {
    base_url: String,
    http: reqwest::Client,
    token: Option<String>,
}

impl ApiClient {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http: reqwest::Client::new(),
            token: None,
        }
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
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

    pub async fn create_secret(&self, name: &str, value: &str) -> AppResult<SecretMeta> {
        self.post_json(
            "/api/v1/secrets",
            &CreateSecret {
                name: name.to_string(),
                value: value.to_string(),
            },
        )
        .await
    }

    pub async fn call_model(
        &self,
        prompt: &str,
        model: Option<&str>,
    ) -> AppResult<ModelCallResponse> {
        self.post_json(
            "/api/v1/model/call",
            &ModelCallRequest {
                prompt: prompt.to_string(),
                model: model.map(str::to_string),
            },
        )
        .await
    }

    pub async fn delete_secret(&self, name: &str) -> AppResult<()> {
        let mut req = self
            .http
            .delete(format!("{}/api/v1/secrets/{name}", self.base_url));
        if let Some(token) = &self.token {
            req = req.bearer_auth(token);
        }
        let resp = req.send().await.map_err(AppError::Http)?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(http_error(status.as_u16(), &body));
        }
        Ok(())
    }

    async fn get_json<R: DeserializeOwned>(&self, path: &str) -> AppResult<R> {
        let mut req = self.http.get(format!("{}{}", self.base_url, path));
        if let Some(token) = &self.token {
            req = req.bearer_auth(token);
        }
        self.send_json(req).await
    }

    async fn post_json<B: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> AppResult<R> {
        let mut req = self
            .http
            .post(format!("{}{}", self.base_url, path))
            .json(body);
        if let Some(token) = &self.token {
            req = req.bearer_auth(token);
        }
        self.send_json(req).await
    }

    async fn send_json<R: DeserializeOwned>(&self, req: reqwest::RequestBuilder) -> AppResult<R> {
        let resp = req.send().await.map_err(AppError::Http)?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(http_error(status.as_u16(), &body));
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
