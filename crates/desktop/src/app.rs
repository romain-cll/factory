//! Root view of the application: OTP code login (email → code), then the signed-in
//! phase (Home) rendered in `home.rs` (secrets, model call, agents, runs).
//! All UI goes through `app_design` (rules R1–R4): no `gpui_kit`, no raw `px()`/colors.

use std::sync::Arc;

use app_design::{
    div, ActiveTheme, AnyElement, App, AppButton, AppContext, AppInput, AppInputEvent, AppLabel,
    Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled, Subscription, Window,
};
use shared::error::AppError;
use shared::types::{Agent, Group, ProviderInfo, Run, SecretMeta};
use uuid::Uuid;

use crate::api::ApiClient;
use crate::home::spawn_home_loads;
use crate::session::{self, Session};

const BASE_URL: &str = "http://127.0.0.1:8080";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    LoginEmail,
    LoginCode,
    Home,
}

pub struct RootView {
    pub(crate) api: ApiClient,
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pub(crate) session: Option<Session>,
    pub(crate) phase: Phase,
    pub(crate) email: Entity<AppInput>,
    pub(crate) code: Entity<AppInput>,
    pub(crate) secret_name: Entity<AppInput>,
    pub(crate) secret_value: Entity<AppInput>,
    pub(crate) prompt: Entity<AppInput>,
    pub(crate) agent_name: Entity<AppInput>,
    pub(crate) agent_mission: Entity<AppInput>,
    pub(crate) run_input: Entity<AppInput>,
    pub(crate) secrets: Vec<SecretMeta>,
    pub(crate) providers: Vec<ProviderInfo>,
    pub(crate) selected_key: Option<Uuid>,
    pub(crate) selected_provider: Option<String>,
    pub(crate) groups: Vec<Group>,
    pub(crate) agents: Vec<Agent>,
    pub(crate) runs: Vec<Run>,
    pub(crate) model_answer: String,
    pub(crate) model_meta: String,
    pub(crate) run_answer: String,
    pub(crate) run_meta: String,
    pub(crate) status: String,
    pub(crate) busy: bool,
    _subscriptions: Vec<Subscription>,
}

struct Inputs {
    email: Entity<AppInput>,
    code: Entity<AppInput>,
    secret_name: Entity<AppInput>,
    secret_value: Entity<AppInput>,
    prompt: Entity<AppInput>,
    agent_name: Entity<AppInput>,
    agent_mission: Entity<AppInput>,
    run_input: Entity<AppInput>,
}

fn build_inputs(window: &mut Window, cx: &mut Context<RootView>) -> Inputs {
    Inputs {
        email: cx.new(|cx| AppInput::new(window, cx, "you@example.com", false)),
        code: cx.new(|cx| AppInput::new(window, cx, "6-digit code", false)),
        secret_name: cx.new(|cx| AppInput::new(window, cx, "mistral_api_key", false)),
        secret_value: cx.new(|cx| AppInput::new(window, cx, "sk-…", true)),
        prompt: cx.new(|cx| AppInput::new(window, cx, "Write a haiku about Rust", false)),
        agent_name: cx.new(|cx| AppInput::new(window, cx, "agent name", false)),
        agent_mission: cx.new(|cx| {
            AppInput::new(
                window,
                cx,
                "mission (sent as the system prompt to the model)",
                false,
            )
        }),
        run_input: cx.new(|cx| AppInput::new(window, cx, "run input", false)),
    }
}

fn subscribe_inputs(inputs: &Inputs, cx: &mut Context<RootView>) -> Vec<Subscription> {
    let mut on_submit =
        |input: &Entity<AppInput>, action: fn(&mut RootView, &mut Context<RootView>)| {
            cx.subscribe(input, move |this, _input, event, cx| {
                if matches!(event, AppInputEvent::Submit) {
                    action(this, cx);
                }
            })
        };
    vec![
        on_submit(&inputs.email, RootView::send_code),
        on_submit(&inputs.code, RootView::verify),
        on_submit(&inputs.secret_name, RootView::save_secret),
        on_submit(&inputs.secret_value, RootView::save_secret),
        on_submit(&inputs.prompt, RootView::call_model),
        on_submit(&inputs.agent_name, RootView::create_agent),
        on_submit(&inputs.agent_mission, RootView::create_agent),
        cx.subscribe(&inputs.run_input, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                if let Some(agent) = this.agents.first().cloned() {
                    this.launch_run(cx, agent.id);
                }
            }
        }),
    ]
}

fn spawn_health(api: &ApiClient, rt: &Arc<tokio::runtime::Runtime>, cx: &mut Context<RootView>) {
    let health_api = api.clone();
    let health_rt = rt.clone();
    cx.spawn(async move |_this, _cx| {
        let result = health_rt
            .spawn(async move { health_api.health().await })
            .await;
        match result {
            Ok(Ok(h)) => {
                tracing::info!(status = %h.status, version = %h.version, "API connected");
            }
            Ok(Err(e)) => tracing::warn!(error = %e, "API unreachable"),
            Err(e) => tracing::warn!(error = %e, "health request interrupted"),
        }
    })
    .detach();
}

impl RootView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        rt: Arc<tokio::runtime::Runtime>,
    ) -> Self {
        let api = ApiClient::new(BASE_URL);
        spawn_health(&api, &rt, cx);
        let inputs = build_inputs(window, cx);
        let subscriptions = subscribe_inputs(&inputs, cx);

        let session = session::load();
        let mut view = Self {
            api,
            rt,
            phase: if session.is_some() {
                Phase::Home
            } else {
                Phase::LoginEmail
            },
            email: inputs.email,
            code: inputs.code,
            secret_name: inputs.secret_name,
            secret_value: inputs.secret_value,
            prompt: inputs.prompt,
            agent_name: inputs.agent_name,
            agent_mission: inputs.agent_mission,
            run_input: inputs.run_input,
            secrets: Vec::new(),
            providers: Vec::new(),
            selected_key: None,
            selected_provider: None,
            groups: Vec::new(),
            agents: Vec::new(),
            runs: Vec::new(),
            model_answer: String::new(),
            model_meta: String::new(),
            run_answer: String::new(),
            run_meta: String::new(),
            status: String::new(),
            busy: false,
            _subscriptions: subscriptions,
            session,
        };
        if let Some(s) = &view.session {
            view.api
                .set_session(Some(s.access_token.clone()), Some(s.refresh_token.clone()));
            spawn_home_loads(&mut view, cx);
        } else {
            view.email.update(cx, |input, cx| input.focus(window, cx));
        }
        view
    }

    pub(crate) fn input_value(input: &Entity<AppInput>, cx: &App) -> String {
        input.read(cx).value(cx).to_string()
    }

    fn send_code(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let email = Self::input_value(&self.email, cx).trim().to_string();
        if email.is_empty() {
            self.status = "Enter your email.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Sending code…".to_string();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.request_code(&email).await })
                .await
            {
                Ok(result) => result.map(|_| {
                    "Code sent — check your mailbox (or the API logs in dev).".to_string()
                }),
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(message) => {
                        this.status = message;
                        this.phase = Phase::LoginCode;
                    }
                    Err(e) => this.status = format!("Error: {e}"),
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
            self.status = "The login code is 6 digits.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Verifying code…".to_string();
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
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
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
                            this.status = format!("Error: session not saved: {e}");
                        } else {
                            this.status = "Signed in.".to_string();
                        }
                        this.api.set_session(
                            Some(session.access_token.clone()),
                            Some(session.refresh_token.clone()),
                        );
                        this.session = Some(session);
                        this.phase = Phase::Home;
                        spawn_home_loads(this, cx);
                    }
                    Err(e) => this.status = format!("Error: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_login_email(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_96()
            .child(AppLabel::new("Sign in — your email"))
            .child(self.email.clone())
            .child(
                AppButton::new("send-code", "Send code")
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
            .child(AppLabel::new("Sign in — 6-digit code"))
            .child(self.code.clone())
            .child(
                AppButton::new("verify", "Sign in")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.verify(cx))),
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
        let status_color = if status.starts_with("Error") {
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
