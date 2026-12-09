//! Root view of the application: OTP code login (email → code), then the app shell
//! (sidebar navigation) with pages rendered in `screens/`.
//! All UI goes through `app_design` (rules R1–R4): no `gpui_kit`, no raw `px()`/colors,
//! and every display string comes from `text::*`

use std::sync::Arc;
use std::time::Duration;

use app_design::{
    div, tokens, AnyElement, App, AppContext, AppIconName, AppInput, AppInputEvent, AppNavItem,
    AppSelectState, AppShell, AppSidebar, Context, Entity, IntoElement, ParentElement, Render,
    Styled, Subscription, Window,
};
use shared::error::{codes, AppError};
use shared::types::{
    Agent, Channel, Message, ProviderInfo, Run, SecretMeta, VerifyCodeResponse, WsCommand, WsEvent,
};
use uuid::Uuid;

use crate::api::ApiClient;
use crate::screens::{self, Page};
use crate::session::{self, Session};
use crate::text;
use crate::ws;

const BASE_URL: &str = "http://127.0.0.1:8080";

const RESEND_COUNTDOWN_SECS: u32 = 60;
const USERNAME_CHECK_DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    LoginEmail,
    LoginCode,
    LoginUsername,
    Home,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UsernameCheck {
    Idle,
    Checking,
    Available,
    Taken,
    Invalid,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingFocus {
    Digit(usize),
    Username,
}

pub struct RootView {
    pub(crate) api: ApiClient,
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pub(crate) session: Option<Session>,
    pub(crate) phase: Phase,
    pub(crate) page: Page,
    pub(crate) sidebar_collapsed: bool,
    pub(crate) email: Entity<AppInput>,
    pub(crate) username: Entity<AppInput>,
    pub(crate) code_digits: Vec<Entity<AppInput>>,
    pub(crate) resend_in: u32,
    pub(crate) resend_generation: u64,
    pub(crate) username_check: UsernameCheck,
    pub(crate) username_check_generation: u64,
    pub(crate) pending_focus: Option<PendingFocus>,
    pub(crate) secret_name: Entity<AppInput>,
    pub(crate) secret_value: Entity<AppInput>,
    pub(crate) prompt: Entity<AppInput>,
    pub(crate) agent_name: Entity<AppInput>,
    pub(crate) agent_mission: Entity<AppInput>,
    pub(crate) run_input: Entity<AppInput>,
    pub(crate) channel_input: Entity<AppInput>,
    pub(crate) secrets: Vec<SecretMeta>,
    pub(crate) providers: Vec<ProviderInfo>,
    pub(crate) selected_key: Option<Uuid>,
    pub(crate) provider_select: AppSelectState,
    pub(crate) provider_select_filled: bool,
    pub(crate) agents: Vec<Agent>,
    pub(crate) runs: Vec<Run>,
    pub(crate) channels: Vec<Channel>,
    pub(crate) messages: Vec<Message>,
    pub(crate) selected_channel: Option<Uuid>,
    pub(crate) ws_cmd: Option<tokio::sync::mpsc::UnboundedSender<WsCommand>>,
    ws_subscriptions: ws::Subscriptions,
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
    username: Entity<AppInput>,
    code_digits: Vec<Entity<AppInput>>,
    secret_name: Entity<AppInput>,
    secret_value: Entity<AppInput>,
    prompt: Entity<AppInput>,
    agent_name: Entity<AppInput>,
    agent_mission: Entity<AppInput>,
    run_input: Entity<AppInput>,
    channel_input: Entity<AppInput>,
}

fn build_inputs(window: &mut Window, cx: &mut Context<RootView>) -> Inputs {
    let mut code_digits = Vec::with_capacity(6);
    for _ in 0..6 {
        code_digits.push(cx.new(|cx| AppInput::new(window, cx, "", false)));
    }
    Inputs {
        email: cx.new(|cx| AppInput::new(window, cx, text::login::email_placeholder(), false)),
        username: cx
            .new(|cx| AppInput::new(window, cx, text::login::username_placeholder(), false)),
        code_digits,
        secret_name: cx.new(|cx| AppInput::new(window, cx, text::keys::name_placeholder(), false)),
        secret_value: cx.new(|cx| AppInput::new(window, cx, text::keys::value_placeholder(), true)),
        prompt: cx.new(|cx| AppInput::new(window, cx, text::model::prompt_placeholder(), false)),
        agent_name: cx.new(|cx| AppInput::new(window, cx, text::agents::name_placeholder(), false)),
        agent_mission: cx
            .new(|cx| AppInput::new(window, cx, text::agents::mission_placeholder(), false)),
        run_input: cx
            .new(|cx| AppInput::new(window, cx, text::agents::run_input_placeholder(), false)),
        channel_input: cx.new(|cx| AppInput::new(window, cx, text::channels::placeholder(), false)),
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
    let mut subs = vec![
        on_submit(&inputs.email, RootView::send_code),
        on_submit(&inputs.username, RootView::submit_username),
        on_submit(&inputs.secret_name, screens::keys::save_secret),
        on_submit(&inputs.secret_value, screens::keys::save_secret),
        on_submit(&inputs.prompt, screens::model::call_model),
        on_submit(&inputs.agent_name, screens::agents::create_agent),
        on_submit(&inputs.agent_mission, screens::agents::create_agent),
        cx.subscribe(&inputs.run_input, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                if let Some(agent) = this.agents.first().cloned() {
                    screens::agents::launch_run(this, cx, agent.id);
                }
            }
        }),
        cx.subscribe(&inputs.channel_input, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Submit) {
                screens::channels::send_message(this, cx);
            }
        }),
        cx.subscribe(&inputs.username, |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Change) {
                this.on_username_change(cx);
            }
        }),
    ];
    for (i, digit) in inputs.code_digits.iter().enumerate() {
        subs.push(cx.subscribe(digit, move |this, _input, event, cx| {
            if matches!(event, AppInputEvent::Change) {
                this.on_digit_change(i, cx);
            } else if matches!(event, AppInputEvent::Submit) {
                this.verify(cx);
            }
        }));
    }
    subs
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
            page: Page::Home,
            sidebar_collapsed: false,
            email: inputs.email,
            username: inputs.username,
            code_digits: inputs.code_digits,
            resend_in: 0,
            resend_generation: 0,
            username_check: UsernameCheck::Idle,
            username_check_generation: 0,
            pending_focus: None,
            secret_name: inputs.secret_name,
            secret_value: inputs.secret_value,
            prompt: inputs.prompt,
            agent_name: inputs.agent_name,
            agent_mission: inputs.agent_mission,
            run_input: inputs.run_input,
            channel_input: inputs.channel_input,
            secrets: Vec::new(),
            providers: Vec::new(),
            selected_key: None,
            provider_select: AppSelectState::new(Vec::new(), None, window, cx),
            provider_select_filled: false,
            agents: Vec::new(),
            runs: Vec::new(),
            channels: Vec::new(),
            messages: Vec::new(),
            selected_channel: None,
            ws_cmd: None,
            ws_subscriptions: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashSet::new(),
            )),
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
            screens::spawn_home_loads(&mut view, cx);
        } else {
            view.email.update(cx, |input, cx| input.focus(window, cx));
        }
        view
    }

    pub(crate) fn input_value(input: &Entity<AppInput>, cx: &App) -> String {
        input.read(cx).value(cx).to_string()
    }

    pub(crate) fn set_status(&mut self, status: String, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }

    pub(crate) fn set_error(&mut self, err: &AppError, cx: &mut Context<Self>) {
        let code = err.code();
        let auth_failure = self.api.session_dead()
            || matches!(
                code,
                codes::AUTH_MISSING_HEADER
                    | codes::AUTH_BAD_FORMAT
                    | codes::AUTH_TOKEN_INVALID
                    | codes::REFRESH_INVALID
            );
        if auth_failure {
            self.logout(cx);
            return;
        }
        self.status = text::errors::display(err);
        cx.notify();
    }

    pub(crate) fn start_ws(&mut self, cx: &mut Context<Self>) {
        if self.ws_cmd.is_some() {
            return;
        }
        let api = self.api.clone();
        let rt = self.rt.clone();
        let rt2 = self.rt.clone();
        let subscriptions = self.ws_subscriptions.clone();
        let (init_tx, init_rx) = tokio::sync::oneshot::channel();
        rt.spawn(async move {
            if let Err(e) = api.ensure_fresh_token().await {
                tracing::warn!(error = %e, "ws: token refresh failed, retrying with current token");
            }
            if let Some(token) = api.access_token() {
                let (cmd_tx, ev_rx) = ws::spawn_ws(api.base_url(), &token, &rt2, subscriptions);
                let _ = init_tx.send((cmd_tx, ev_rx));
            }
        });
        cx.spawn(async move |this, cx| {
            let Ok((cmd_tx, mut ev_rx)) = init_rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.api.session_dead() {
                    this.logout(cx);
                    return;
                }
                this.ws_cmd = Some(cmd_tx);
                if let Some(channel_id) = this.selected_channel {
                    if let Some(cmd) = &this.ws_cmd {
                        let _ = cmd.send(WsCommand::Subscribe { channel_id });
                    }
                }
            });
            while let Some(event) = ev_rx.recv().await {
                let _ = this.update(cx, |this, cx| match event {
                    WsEvent::MessageCreated {
                        channel_id,
                        message,
                    } => {
                        if this.selected_channel == Some(channel_id)
                            && !this.messages.iter().any(|m| m.id == message.id)
                        {
                            this.messages.push(message);
                            cx.notify();
                        }
                    }
                    WsEvent::RunUpdated { channel_id, .. } => {
                        if this.selected_channel == Some(channel_id) {
                            this.refresh_runs(cx);
                            this.refresh_messages(cx);
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn send_code(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let email = Self::input_value(&self.email, cx).trim().to_string();
        if email.is_empty() {
            self.set_status(text::login::enter_email().to_string(), cx);
            return;
        }
        self.busy = true;
        self.set_status(text::login::sending_code().to_string(), cx);
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.request_code(&email).await })
                .await
            {
                Ok(result) => result.map(|_| text::login::code_sent().to_string()),
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(message) => {
                        this.status = message;
                        this.phase = Phase::LoginCode;
                        this.start_resend_countdown(cx);
                    }
                    Err(e) => this.set_error(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_resend_countdown(&mut self, cx: &mut Context<Self>) {
        self.resend_in = RESEND_COUNTDOWN_SECS;
        self.resend_generation += 1;
        let generation = self.resend_generation;
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| loop {
            if rt
                .spawn(async move { tokio::time::sleep(Duration::from_secs(1)).await })
                .await
                .is_err()
            {
                return;
            }
            let keep_going = this
                .update(cx, |this, cx| {
                    if this.resend_generation != generation || this.phase != Phase::LoginCode {
                        return false;
                    }
                    this.resend_in = this.resend_in.saturating_sub(1);
                    cx.notify();
                    this.resend_in > 0
                })
                .unwrap_or(false);
            if !keep_going {
                return;
            }
        })
        .detach();
    }

    pub(crate) fn resend_code(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.resend_in > 0 || self.phase != Phase::LoginCode {
            return;
        }
        self.busy = true;
        self.set_status(text::login::sending_code().to_string(), cx);
        let email = Self::input_value(&self.email, cx).trim().to_string();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.request_code(&email).await })
                .await
            {
                Ok(result) => result.map(|_| text::login::code_sent().to_string()),
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(message) => {
                        this.status = message;
                        this.start_resend_countdown(cx);
                    }
                    Err(e) => this.set_error(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        match self.phase {
            Phase::LoginCode => {
                self.phase = Phase::LoginEmail;
                self.resend_generation += 1;
                self.resend_in = 0;
            }
            Phase::LoginUsername => self.phase = Phase::LoginCode,
            Phase::LoginEmail | Phase::Home => {}
        }
        cx.notify();
    }

    fn assembled_code(&self, cx: &App) -> String {
        let raw: String = self
            .code_digits
            .iter()
            .map(|d| d.read(cx).value(cx).to_string())
            .collect();
        raw.chars().filter(char::is_ascii_digit).take(6).collect()
    }

    fn on_digit_change(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.phase != Phase::LoginCode {
            return;
        }
        let value = Self::input_value(&self.code_digits[index], cx);
        if value.is_empty() {
            if index > 0 {
                self.pending_focus = Some(PendingFocus::Digit(index - 1));
                cx.notify();
            }
            return;
        }
        if index < 5 {
            self.pending_focus = Some(PendingFocus::Digit(index + 1));
            cx.notify();
        }
        if self.assembled_code(cx).len() == 6 {
            self.verify(cx);
        }
    }

    fn on_username_change(&mut self, cx: &mut Context<Self>) {
        if self.phase != Phase::LoginUsername {
            return;
        }
        let value = Self::input_value(&self.username, cx)
            .trim()
            .to_ascii_lowercase();
        if value.is_empty() {
            self.username_check = UsernameCheck::Idle;
            cx.notify();
            return;
        }
        self.username_check = UsernameCheck::Checking;
        self.username_check_generation += 1;
        let generation = self.username_check_generation;
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            if rt
                .spawn(async move { tokio::time::sleep(USERNAME_CHECK_DEBOUNCE).await })
                .await
                .is_err()
            {
                return;
            }
            let outcome = match rt
                .spawn({
                    let api = api.clone();
                    let value = value.clone();
                    async move { api.username_available(&value).await }
                })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                if this.username_check_generation != generation {
                    return;
                }
                this.username_check = match outcome {
                    Ok(a) if a.valid && a.available => UsernameCheck::Available,
                    Ok(a) if a.valid => UsernameCheck::Taken,
                    Ok(_) => UsernameCheck::Invalid,
                    Err(_) => UsernameCheck::Idle,
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn submit_username(&mut self, cx: &mut Context<Self>) {
        if self.phase == Phase::LoginUsername {
            self.verify(cx);
        }
    }

    pub(crate) fn verify(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let email = Self::input_value(&self.email, cx).trim().to_string();
        let code = self.assembled_code(cx);
        if code.len() != 6 {
            self.set_status(text::login::code_6_digits().to_string(), cx);
            return;
        }
        let unique_username = if self.phase == Phase::LoginUsername {
            let value = Self::input_value(&self.username, cx).trim().to_string();
            if value.is_empty() {
                self.set_status(text::login::username_label().to_string(), cx);
                return;
            }
            Some(value)
        } else {
            None
        };
        self.busy = true;
        self.set_status(text::login::verifying().to_string(), cx);
        let api = self.api.clone();
        let rt = self.rt.clone();
        let email_spawn = email.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move {
                    api.verify_code(&email_spawn, &code, unique_username.as_deref())
                        .await
                })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(VerifyCodeResponse::SignupRequired) => {
                        this.phase = Phase::LoginUsername;
                        this.username_check = UsernameCheck::Idle;
                        this.pending_focus = Some(PendingFocus::Username);
                    }
                    Ok(VerifyCodeResponse::Authenticated {
                        access_token,
                        refresh_token,
                        account_id,
                        workspace_id,
                    }) => {
                        let session = Session {
                            email: email.clone(),
                            access_token,
                            refresh_token,
                            account_id,
                            workspace_id,
                        };
                        if let Err(e) = session::save(&session) {
                            tracing::warn!(error = %e, "session not saved");
                            this.status = text::login::session_save_failed().to_string();
                        } else {
                            this.status = text::login::signed_in().to_string();
                        }
                        this.api.set_session(
                            Some(session.access_token.clone()),
                            Some(session.refresh_token.clone()),
                        );
                        this.session = Some(session);
                        this.phase = Phase::Home;
                        screens::spawn_home_loads(this, cx);
                    }
                    Err(e) => this.set_error(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn logout(&mut self, cx: &mut Context<Self>) {
        session::clear();
        self.api.set_session(None, None);
        self.session = None;
        self.phase = Phase::LoginEmail;
        self.secrets.clear();
        self.agents.clear();
        self.runs.clear();
        self.channels.clear();
        self.messages.clear();
        self.selected_channel = None;
        self.set_status(text::home::signed_out().to_string(), cx);
    }

    fn render_shell(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let collapsed = self.sidebar_collapsed;
        let nav_item = |id: &'static str,
                        icon: AppIconName,
                        label: &'static str,
                        page: Page,
                        cx: &mut Context<Self>| {
            AppNavItem::new(id, icon, label, self.page == page)
                .collapsed(collapsed)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.page = page;
                    cx.notify();
                }))
        };
        let sidebar = AppSidebar::new(text::app::title())
            .collapsed(collapsed)
            .on_toggle(cx.listener(|this, _event, _window, cx| {
                this.sidebar_collapsed = !this.sidebar_collapsed;
                cx.notify();
            }))
            .item(nav_item(
                "nav-home",
                AppIconName::House,
                text::nav::home(),
                Page::Home,
                cx,
            ))
            .item(nav_item(
                "nav-channels",
                AppIconName::Hash,
                text::nav::channels(),
                Page::Channels,
                cx,
            ))
            .item(nav_item(
                "nav-agents",
                AppIconName::Bot,
                text::nav::agents(),
                Page::Agents,
                cx,
            ))
            .item(nav_item(
                "nav-model",
                AppIconName::Cpu,
                text::nav::model(),
                Page::Model,
                cx,
            ))
            .item(nav_item(
                "nav-keys",
                AppIconName::KeyRound,
                text::nav::keys(),
                Page::Keys,
                cx,
            ));

        let page: AnyElement = match self.page {
            Page::Home => screens::home::render(self, cx).into_any_element(),
            Page::Channels => screens::channels::render(self, cx).into_any_element(),
            Page::Agents => screens::agents::render(self, cx).into_any_element(),
            Page::Model => screens::model::render(self, cx).into_any_element(),
            Page::Keys => screens::keys::render(self, cx).into_any_element(),
        };

        let status = self.status.clone();
        let t = tokens(cx);
        let status_color = if self.status.starts_with("Error") {
            t.blocked.ink
        } else {
            t.muted
        };
        AppShell::new(
            sidebar,
            div().flex().flex_col().size_full().child(page).child(
                div()
                    .w_full()
                    .px(t.space_7)
                    .py(t.space_3)
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .text_size(t.small.size)
                    .line_height(t.small.leading)
                    .text_color(status_color)
                    .child(status),
            ),
        )
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.pending_focus.take() {
            Some(PendingFocus::Digit(index)) => {
                if let Some(digit) = self.code_digits.get(index) {
                    digit.update(cx, |input, cx| input.focus(window, cx));
                }
            }
            Some(PendingFocus::Username) => {
                self.username
                    .update(cx, |input, cx| input.focus(window, cx));
            }
            None => {}
        }
        if self.phase == Phase::Home && !self.provider_select_filled && !self.providers.is_empty() {
            let labels = self.providers.iter().map(|p| p.name.clone()).collect();
            self.provider_select.set_items(labels, window, cx);
            self.provider_select_filled = true;
        }
        match self.phase {
            Phase::LoginEmail | Phase::LoginCode | Phase::LoginUsername => {
                screens::login::render(self, window.focused(cx).as_ref(), cx).into_any_element()
            }
            Phase::Home => self.render_shell(cx).into_any_element(),
        }
    }
}
