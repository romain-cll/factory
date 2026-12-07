//! Vue racine de l'application : login par code OTP (email → code), puis écran
//! d'accueil listant les secrets enregistrés et permettant d'en ajouter (clé provider).
//! Toute l'UI passe par `app_design` (règles R1–R4) : pas de `gpui_kit`, pas de `px()`/couleur raw.

use std::sync::Arc;

use app_design::{
    div, ActiveTheme, AnyElement, App, AppButton, AppContext, AppInput, AppInputEvent, AppLabel,
    Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled, Subscription, Window,
};
use shared::error::AppError;
use shared::types::SecretMeta;

use crate::api::ApiClient;
use crate::session::{self, Session};

const BASE_URL: &str = "http://127.0.0.1:8080";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    LoginEmail,
    LoginCode,
    Home,
}

pub struct RootView {
    api: ApiClient,
    rt: Arc<tokio::runtime::Runtime>,
    session: Option<Session>,
    phase: Phase,
    email: Entity<AppInput>,
    code: Entity<AppInput>,
    secret_name: Entity<AppInput>,
    secret_value: Entity<AppInput>,
    prompt: Entity<AppInput>,
    secrets: Vec<SecretMeta>,
    model_answer: String,
    model_meta: String,
    status: String,
    busy: bool,
    _subscriptions: Vec<Subscription>,
}

impl RootView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        rt: Arc<tokio::runtime::Runtime>,
    ) -> Self {
        let api = ApiClient::new(BASE_URL);
        let health_api = api.clone();
        let health_rt = rt.clone();
        cx.spawn(async move |_this, _cx| {
            let result = health_rt
                .spawn(async move { health_api.health().await })
                .await;
            match result {
                Ok(Ok(h)) => {
                    tracing::info!(status = %h.status, version = %h.version, "API connectée");
                }
                Ok(Err(e)) => tracing::warn!(error = %e, "API injoignable"),
                Err(e) => tracing::warn!(error = %e, "requête health interrompue"),
            }
        })
        .detach();

        let email = cx.new(|cx| AppInput::new(window, cx, "toi@exemple.com", false));
        let code = cx.new(|cx| AppInput::new(window, cx, "code à 6 chiffres", false));
        let secret_name = cx.new(|cx| AppInput::new(window, cx, "mistral_api_key", false));
        let secret_value = cx.new(|cx| AppInput::new(window, cx, "sk-…", true));
        let prompt = cx.new(|cx| AppInput::new(window, cx, "Écris un haïku sur Rust", false));

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(&email, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                this.send_code(cx);
            }
        }));
        subscriptions.push(cx.subscribe(&code, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                this.verify(cx);
            }
        }));
        subscriptions.push(cx.subscribe(&secret_name, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                this.save_secret(cx);
            }
        }));
        subscriptions.push(cx.subscribe(&secret_value, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                this.save_secret(cx);
            }
        }));
        subscriptions.push(cx.subscribe(&prompt, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                this.call_model(cx);
            }
        }));

        let session = session::load();
        let mut view = Self {
            api,
            rt,
            phase: if session.is_some() {
                Phase::Home
            } else {
                Phase::LoginEmail
            },
            email,
            code,
            secret_name,
            secret_value,
            prompt,
            secrets: Vec::new(),
            model_answer: String::new(),
            model_meta: String::new(),
            status: String::new(),
            busy: false,
            _subscriptions: subscriptions,
            session,
        };
        if let Some(s) = &view.session {
            view.api
                .set_session(Some(s.access_token.clone()), Some(s.refresh_token.clone()));
            view.refresh_secrets(cx);
        } else {
            view.email.update(cx, |input, cx| input.focus(window, cx));
        }
        view
    }

    fn input_value(input: &Entity<AppInput>, cx: &App) -> String {
        input.read(cx).value(cx).to_string()
    }

    fn send_code(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let email = Self::input_value(&self.email, cx).trim().to_string();
        if email.is_empty() {
            self.status = "Indique ton email.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Envoi du code…".to_string();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.request_code(&email).await })
                .await
            {
                Ok(result) => result.map(|_| {
                    "Code envoyé — vérifie ta boîte mail (ou les logs de l'API en dev).".to_string()
                }),
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(message) => {
                        this.status = message;
                        this.phase = Phase::LoginCode;
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn verify(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let email = Self::input_value(&self.email, cx).trim().to_string();
        let code = Self::input_value(&self.code, cx).trim().to_string();
        if code.len() != 6 {
            self.status = "Le code de connexion fait 6 chiffres.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Vérification du code…".to_string();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        let email_spawn = email.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.verify_code(&email_spawn, &code).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(resp) => {
                        let session = Session {
                            email: email.clone(),
                            access_token: resp.access_token,
                            refresh_token: resp.refresh_token,
                            account_id: resp.account_id,
                            workspace_id: resp.workspace_id,
                        };
                        if let Err(e) = session::save(&session) {
                            this.status = format!("Erreur: session non sauvegardée: {e}");
                        } else {
                            this.status = "Connecté.".to_string();
                        }
                        this.api.set_session(
                            Some(session.access_token.clone()),
                            Some(session.refresh_token.clone()),
                        );
                        this.session = Some(session);
                        this.phase = Phase::Home;
                        this.refresh_secrets(cx);
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_secret(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let name = Self::input_value(&self.secret_name, cx).trim().to_string();
        let value = Self::input_value(&self.secret_value, cx);
        if name.is_empty() || value.is_empty() {
            self.status = "Nom et valeur requis.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Enregistrement (chiffré côté serveur)…".to_string();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        let name_spawn = name.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.create_secret(&name_spawn, &value).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(_) => {
                        this.status =
                            format!("Secret « {name} » enregistré (chiffré, jamais affiché).");
                        this.refresh_secrets(cx);
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn delete_secret(&mut self, cx: &mut Context<Self>, name: String) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = format!("Suppression de « {name} »…");
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        let name_req = name.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.delete_secret(&name_req).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(()) => {
                        this.status = format!("Secret « {name} » supprimé.");
                        this.refresh_secrets(cx);
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_secrets(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_secrets().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(secrets) => this.secrets = secrets,
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn call_model(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let prompt = Self::input_value(&self.prompt, cx).trim().to_string();
        if prompt.is_empty() {
            self.status = "Indique un prompt.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Appel du modèle via l'API (clé déchiffrée côté serveur)…".to_string();
        self.model_answer.clear();
        self.model_meta.clear();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.call_model(&prompt, None).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(resp) => {
                        this.model_answer = resp.content;
                        this.model_meta = format!(
                            "{} — {} tokens in / {} out — coût ≈ {:.6} € — {} ms",
                            resp.model,
                            resp.prompt_tokens,
                            resp.completion_tokens,
                            resp.cost_eur.unwrap_or(0.0),
                            resp.latency_ms
                        );
                        this.status = "Appel journalisé dans events (category=model).".to_string();
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        session::clear();
        self.api.set_session(None, None);
        self.session = None;
        self.phase = Phase::LoginEmail;
        self.secrets.clear();
        self.status = "Déconnecté.".to_string();
        cx.notify();
    }

    fn render_login_email(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_96()
            .child(AppLabel::new("Connexion — ton email"))
            .child(self.email.clone())
            .child(
                AppButton::new("send-code", "Envoyer le code")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.send_code(cx))),
            )
    }

    fn render_login_code(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_96()
            .child(AppLabel::new("Connexion — code à 6 chiffres"))
            .child(self.code.clone())
            .child(
                AppButton::new("verify", "Se connecter")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.verify(cx))),
            )
    }

    fn render_home(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let email = Self::input_value(&self.email, cx);
        let secret_rows: Vec<_> = self
            .secrets
            .iter()
            .map(|s| {
                let name = s.name.clone();
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().foreground)
                            .child(format!(
                                "{} — clé v{}, maj le {}",
                                s.name,
                                s.key_version,
                                s.updated_at.format("%d/%m/%Y %H:%M")
                            )),
                    )
                    .child(
                        AppButton::new(format!("del-{}", s.name), "Supprimer")
                            .ghost()
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                this.delete_secret(cx, name.clone());
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_96()
            .child(AppLabel::new(format!("Connecté en tant que {email}")))
            .child(AppLabel::new(
                "Secrets enregistrés (les valeurs ne sont jamais affichées)",
            ))
            .child(if secret_rows.is_empty() {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Aucun secret pour l'instant.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(secret_rows)
                    .into_any_element()
            })
            .child(AppLabel::new("Nouveau secret (ex. clé Mistral)"))
            .child(self.secret_name.clone())
            .child(self.secret_value.clone())
            .child(
                AppButton::new("save-secret", "Enregistrer la clé")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.save_secret(cx))),
            )
            .child(AppLabel::new(
                "Appel modèle (clé envoyée au serveur, jamais au client)",
            ))
            .child(self.prompt.clone())
            .child(
                AppButton::new("call-model", "Appeler le modèle")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.call_model(cx))),
            )
            .child(if self.model_answer.is_empty() {
                div().into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .child(self.model_answer.clone())
                    .into_any_element()
            })
            .child(if self.model_meta.is_empty() {
                div().into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.model_meta.clone())
                    .into_any_element()
            })
            .child(
                AppButton::new("logout", "Se déconnecter")
                    .ghost()
                    .on_click(cx.listener(|this, _event, _window, cx| this.logout(cx))),
            )
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content: AnyElement = match self.phase {
            Phase::LoginEmail => self.render_login_email(cx).into_any_element(),
            Phase::LoginCode => self.render_login_code(cx).into_any_element(),
            Phase::Home => self.render_home(cx).into_any_element(),
        };
        let status = self.status.clone();
        let status_color = if status.starts_with("Erreur") {
            cx.theme().danger
        } else {
            cx.theme().muted_foreground
        };
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .child("Factory"),
            )
            .child(content)
            .child(div().text_sm().text_color(status_color).child(status))
    }
}
