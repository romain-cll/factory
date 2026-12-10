//! Root view of the application: OTP code login (email → code), then the app shell
//! (sidebar navigation) with pages rendered in `screens/`.
//! All UI goes through `app_design` (rules R1–R4): no `gpui_kit`, no raw `px()`/colors,
//! and every display string comes from `text::*`

use std::sync::Arc;
use std::time::Duration;

use app_design::{
    div, rem, sidebar_icon, tokens, AnyElement, App, AppContext, AppIcon, AppIconName, AppInput,
    AppInputEvent, AppOtpEvent, AppOtpInput, AppSelectState, AppShell, AppSidebar, AppSidebarGroup,
    AppSidebarHeader, AppSidebarMenu, AppSidebarMenuItem, AppSidebarToggle, Context, Entity,
    IntoElement, ParentElement, Render, Styled, Subscription, Window,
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
    Code,
    CodeClear,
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
    pub(crate) code: Entity<AppOtpInput>,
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
    code: Entity<AppOtpInput>,
    secret_name: Entity<AppInput>,
    secret_value: Entity<AppInput>,
    prompt: Entity<AppInput>,
    agent_name: Entity<AppInput>,
    agent_mission: Entity<AppInput>,
    run_input: Entity<AppInput>,
    channel_input: Entity<AppInput>,
}

fn build_inputs(window: &mut Window, cx: &mut Context<RootView>) -> Inputs {
    Inputs {
        email: cx.new(|cx| AppInput::new(window, cx, text::login::email_placeholder(), false)),
        username: cx
            .new(|cx| AppInput::new(window, cx, text::login::username_placeholder(), false)),
        code: cx.new(|cx| AppOtpInput::new(window, cx, 6)),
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
    subs.push(cx.subscribe(&inputs.code, |this, _input, event, cx| {
        if matches!(event, AppOtpEvent::Complete) {
            this.verify(cx);
        }
    }));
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
            page: Page::Channels,
            sidebar_collapsed: false,
            email: inputs.email,
            username: inputs.username,
            code: inputs.code,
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
        let weak = cx.weak_entity();
        view.username.update(cx, |input, _cx| {
            input.set_prefix_fn(|app| {
                div()
                    .text_color(tokens(app).muted)
                    .child("@")
                    .into_any_element()
            });
            input.set_suffix_fn(move |app| {
                let check = weak
                    .upgrade()
                    .map_or(UsernameCheck::Idle, |view| view.read(app).username_check);
                screens::login::username_badge(check, app)
            });
        });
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
            return;
        }
        self.busy = true;
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.request_code(&email).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(_) => {
                        this.phase = Phase::LoginCode;
                        this.pending_focus = Some(PendingFocus::CodeClear);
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
        let email = Self::input_value(&self.email, cx).trim().to_string();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.request_code(&email).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("task interrupted: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(_) => {
                        this.pending_focus = Some(PendingFocus::CodeClear);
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
            Phase::LoginUsername => {
                self.phase = Phase::LoginCode;
                self.pending_focus = Some(PendingFocus::Code);
            }
            Phase::LoginEmail | Phase::Home => {}
        }
        cx.notify();
    }

    fn code_value(&self, cx: &App) -> String {
        self.code
            .read(cx)
            .value(cx)
            .chars()
            .filter(char::is_ascii_digit)
            .take(6)
            .collect()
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
        let code = self.code_value(cx);
        if code.len() != 6 {
            return;
        }
        let unique_username = if self.phase == Phase::LoginUsername {
            let value = Self::input_value(&self.username, cx).trim().to_string();
            if value.is_empty() {
                return;
            }
            Some(value)
        } else {
            None
        };
        self.busy = true;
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
        self.page = Page::Channels;
        self.secrets.clear();
        self.agents.clear();
        self.runs.clear();
        self.channels.clear();
        self.messages.clear();
        self.selected_channel = None;
        self.set_status(text::home::signed_out().to_string(), cx);
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AppSidebar {
        let collapsed = self.sidebar_collapsed;
        let current_page = self.page;
        let selected_channel = self.selected_channel;

        let workspace_label = self
            .session
            .as_ref()
            .map_or_else(String::new, |s| text::sidebar::workspace(&s.workspace_id));
        let header = AppSidebarHeader::new()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .overflow_hidden()
                    .child(workspace_label.clone())
                    .child(AppIcon::new(AppIconName::ChevronsUpDown).size(rem(14.0))),
            )
            .menu_item(workspace_label, true, |_event, _window, _cx| {});

        let nav_item =
            |icon: AppIconName, label: &'static str, page: Page, cx: &mut Context<Self>| {
                AppSidebarMenuItem::new(label)
                    .icon(sidebar_icon(icon))
                    .active(current_page == page)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.page = page;
                        cx.notify();
                    }))
            };
        let group_nav = AppSidebarGroup::new(text::sidebar::group_nav()).child(
            AppSidebarMenu::new().children([
                nav_item(AppIconName::House, text::nav::home(), Page::Home, cx),
                nav_item(AppIconName::Bot, text::nav::agents(), Page::Agents, cx),
                nav_item(AppIconName::Cpu, text::nav::model(), Page::Model, cx),
                nav_item(AppIconName::KeyRound, text::nav::keys(), Page::Keys, cx),
            ]),
        );

        let channel_item = |c: &Channel, cx: &mut Context<Self>| {
            let id = c.id;
            let label = text::channels::channel_label(c.name.as_deref().unwrap_or(""));
            AppSidebarMenuItem::new(label)
                .icon(sidebar_icon(AppIconName::Hash))
                .active(selected_channel == Some(id))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.page = Page::Channels;
                    this.select_channel(id, cx);
                }))
        };
        let mut root_items: Vec<AppSidebarMenuItem> = Vec::new();
        for c in self
            .channels
            .iter()
            .filter(|c| c.kind != "category" && c.parent_id.is_none())
        {
            root_items.push(channel_item(c, cx));
        }
        let mut category_items: Vec<AppSidebarMenuItem> = Vec::new();
        for category in self.channels.iter().filter(|c| c.kind == "category") {
            let mut children: Vec<AppSidebarMenuItem> = Vec::new();
            for c in self
                .channels
                .iter()
                .filter(|c| c.kind != "category" && c.parent_id == Some(category.id))
            {
                children.push(channel_item(c, cx));
            }
            let label = text::channels::category_label(category.name.as_deref().unwrap_or(""));
            category_items.push(
                AppSidebarMenuItem::new(label)
                    .icon(sidebar_icon(AppIconName::Folder))
                    .click_to_toggle(true)
                    .default_open(true)
                    .children(children),
            );
        }
        let group_channels = AppSidebarGroup::new(text::sidebar::group_channels())
            .child(AppSidebarMenu::new().children(root_items.into_iter().chain(category_items)));

        AppSidebar::new("app-sidebar")
            .collapsed(collapsed)
            .header(header)
            .child(group_nav)
            .child(group_channels)
    }

    fn render_shell(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = self.render_sidebar(cx);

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
            Some(PendingFocus::Code) => {
                self.code.update(cx, |code, cx| code.focus(window, cx));
            }
            Some(PendingFocus::CodeClear) => {
                self.code.update(cx, |code, cx| {
                    code.clear(window, cx);
                    code.focus(window, cx);
                });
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
                screens::login::render(self, cx).into_any_element()
            }
            Phase::Home => self.render_shell(cx).into_any_element(),
        }
    }
}

/// The sidebar toggle lives in the page header (content side), not in the sidebar header.
pub(crate) fn sidebar_toggle(view: &RootView, cx: &mut Context<RootView>) -> AppSidebarToggle {
    AppSidebarToggle::new()
        .collapsed(view.sidebar_collapsed)
        .accessibility_label(text::sidebar::toggle_sidebar())
        .on_click(cx.listener(|this, _event, _window, cx| {
            this.sidebar_collapsed = !this.sidebar_collapsed;
            cx.notify();
        }))
}
