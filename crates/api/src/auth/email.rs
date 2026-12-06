//! Envoi d'emails transactionnels (OTP) via une interface remplaçable.
//! Implémentation bêta : Resend (clé API via `RESEND_API_KEY`). Pas de SMTP à maintenir.

use shared::error::{AppError, AppResult};

pub trait EmailSender: Send + Sync {
    fn send_otp<'a>(
        &'a self,
        to: &'a str,
        code: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = AppResult<()>> + Send + 'a>>;
}

pub struct ResendSender {
    api_key: String,
    from: String,
    to_override: Option<String>,
    http: reqwest::Client,
}

impl ResendSender {
    pub fn new(api_key: String, from: String, to_override: Option<String>) -> Self {
        Self {
            api_key,
            from,
            to_override,
            http: reqwest::Client::new(),
        }
    }
}

impl EmailSender for ResendSender {
    fn send_otp<'a>(
        &'a self,
        to: &'a str,
        code: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = AppResult<()>> + Send + 'a>> {
        Box::pin(async move {
            let to = self.to_override.as_deref().unwrap_or(to);
            let body = serde_json::json!({
                "from": self.from,
                "to": [to],
                "subject": "Votre code de connexion Factory",
                "text": format!("Votre code de connexion est : {code}\nIl expire dans 10 minutes."),
            });
            let resp = self
                .http
                .post("https://api.resend.com/emails")
                .bearer_auth(&self.api_key)
                .json(&body)
                .send()
                .await
                .map_err(AppError::Http)?;
            if resp.status().is_success() {
                Ok(())
            } else {
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                Err(AppError::Internal(format!(
                    "resend a renvoyé {status}: {text}"
                )))
            }
        })
    }
}

pub struct LogSender;

impl EmailSender for LogSender {
    fn send_otp<'a>(
        &'a self,
        to: &'a str,
        code: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = AppResult<()>> + Send + 'a>> {
        Box::pin(async move {
            tracing::info!(to, code, "OTP (mode log, pas d'envoi réel)");
            Ok(())
        })
    }
}
