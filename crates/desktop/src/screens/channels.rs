//! Channels screen: channel list on the left, message thread + composer on the
//! right. Subscribes to the channel's WebSocket room on selection so new
//! messages and run updates arrive live.

use app_design::{
    div, tokens, AnyElement, AppButton, AppLabel, AppPage, Context, FluentBuilder,
    InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
};
use shared::error::AppError;
use shared::types::{Channel, WsCommand};
use uuid::Uuid;

use crate::app::RootView;
use crate::text;

impl RootView {
    pub(crate) fn refresh_channels(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_channels().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(channels) => {
                    this.channels = channels;
                    if this.selected_channel.is_none() {
                        if let Some(first) = this
                            .channels
                            .iter()
                            .find(|c| c.kind == "channel")
                            .map(|c| c.id)
                        {
                            this.select_channel(first, cx);
                        }
                    }
                    cx.notify();
                }
                Err(e) => this.set_error(&e, cx),
            });
        })
        .detach();
    }

    pub(crate) fn select_channel(&mut self, channel_id: Uuid, cx: &mut Context<Self>) {
        if let Some(previous) = self.selected_channel {
            if let Some(cmd) = &self.ws_cmd {
                let _ = cmd.send(WsCommand::Unsubscribe {
                    channel_id: previous,
                });
            }
        }
        self.selected_channel = Some(channel_id);
        if let Some(cmd) = &self.ws_cmd {
            let _ = cmd.send(WsCommand::Subscribe { channel_id });
        }
        self.refresh_messages(cx);
        cx.notify();
    }

    pub(crate) fn refresh_messages(&mut self, cx: &mut Context<Self>) {
        let Some(channel_id) = self.selected_channel else {
            return;
        };
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.list_messages(channel_id).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(messages) => {
                    this.messages = messages;
                    cx.notify();
                }
                Err(e) => this.set_error(&e, cx),
            });
        })
        .detach();
    }
}

pub(crate) fn send_message(view: &mut RootView, cx: &mut Context<RootView>) {
    if view.busy {
        return;
    }
    let Some(channel_id) = view.selected_channel else {
        view.set_status(text::channels::pick_channel().to_string(), cx);
        return;
    };
    let body = RootView::input_value(&view.channel_input, cx)
        .trim()
        .to_string();
    if body.is_empty() {
        return;
    }
    view.busy = true;
    let api = view.api.clone();
    let rt = view.rt.clone();
    cx.spawn(async move |this, cx| {
        let outcome = match rt
            .spawn(async move { api.post_message(channel_id, &body).await })
            .await
        {
            Ok(result) => result,
            Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
        };
        let _ = this.update(cx, |this, cx| {
            this.busy = false;
            match outcome {
                Ok(message) => {
                    if !this.messages.iter().any(|m| m.id == message.id) {
                        this.messages.push(message);
                    }
                    cx.notify();
                }
                Err(e) => this.set_error(&e, cx),
            }
        });
    })
    .detach();
}

pub(crate) fn render(view: &mut RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let selected = view.selected_channel;

    let channel_list: Vec<AnyElement> = view
        .channels
        .iter()
        .map(|c| channel_row(c, selected == Some(c.id), cx))
        .collect();

    let message_list: Vec<AnyElement> = view
        .messages
        .iter()
        .map(|m| message_row(m, &view.agents, cx))
        .collect();

    let t = tokens(cx);

    AppPage::new(text::channels::title()).child(
        div()
            .flex()
            .flex_row()
            .w_full()
            .h_full()
            .child(
                div()
                    .w(t.w_sidebar)
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap(t.space_1)
                    .border_r_1()
                    .border_color(t.border_subtle)
                    .p(t.space_3)
                    .child(AppLabel::new(text::channels::list_title()))
                    .children(channel_list),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("messages-scroll")
                            .flex_1()
                            .w_full()
                            .overflow_y_scroll()
                            .p(t.space_4)
                            .flex()
                            .flex_col()
                            .gap(t.space_3)
                            .children(message_list),
                    )
                    .child(
                        div()
                            .w_full()
                            .p(t.space_3)
                            .border_t_1()
                            .border_color(t.border_subtle)
                            .child(view.channel_input.clone())
                            .child(
                                AppButton::new("send-message", text::channels::send())
                                    .primary()
                                    .disabled(view.busy || selected.is_none())
                                    .on_click(
                                        cx.listener(|this, _e, _w, cx| send_message(this, cx)),
                                    ),
                            ),
                    ),
            ),
    )
}

fn channel_row(c: &Channel, active: bool, cx: &mut Context<RootView>) -> AnyElement {
    let t = tokens(cx);
    let label = match c.kind.as_str() {
        "category" => c.name.clone().unwrap_or_default().to_uppercase(),
        _ => format!("# {}", c.name.clone().unwrap_or_default()),
    };
    let id = c.id;
    div()
        .id(format!("channel-{id}"))
        .w_full()
        .px(t.space_2)
        .py(t.space_1)
        .rounded(t.radius_md)
        .cursor_pointer()
        .when(active, |this| this.bg(t.fill_active).text_color(t.ink))
        .when(!active, |this| {
            this.text_color(t.ink_3).hover(|s| s.bg(t.fill))
        })
        .text_size(t.small.size)
        .child(label)
        .on_click(cx.listener(move |this, _e, _w, cx| this.select_channel(id, cx)))
        .into_any_element()
}

fn message_row(
    m: &shared::types::Message,
    agents: &[shared::types::Agent],
    cx: &mut Context<RootView>,
) -> AnyElement {
    let t = tokens(cx);
    let author = m
        .actor_agent_id
        .and_then(|id| agents.iter().find(|a| a.id == id).map(|a| a.name.clone()))
        .unwrap_or_else(|| "you".to_string());
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(t.space_1)
        .child(
            div()
                .flex()
                .flex_row()
                .gap(t.space_2)
                .child(
                    div()
                        .text_size(t.small.size)
                        .font_weight(t.body.weight)
                        .text_color(t.ink)
                        .child(author),
                )
                .child(
                    div()
                        .text_size(t.small.size)
                        .text_color(t.muted)
                        .child(m.created_at.format("%H:%M").to_string()),
                ),
        )
        .child(
            div()
                .text_size(t.body.size)
                .line_height(t.body.leading)
                .text_color(t.ink_2)
                .child(m.body.clone()),
        )
        .into_any_element()
}
