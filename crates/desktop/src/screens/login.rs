//! Login screen: email → OTP code.

use app_design::{div, tokens, AppButton, AppLabel, Context, IntoElement, ParentElement, Styled};

use crate::app::{Phase, RootView};
use crate::text;

impl RootView {
    fn render_login_email(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_96()
            .child(AppLabel::new(text::login::email_label()))
            .child(self.email.clone())
            .child(AppLabel::new(text::login::username_label()))
            .child(self.username.clone())
            .child(
                AppButton::new("send-code", text::login::send_code())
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
            .child(AppLabel::new(text::login::code_label()))
            .child(self.code.clone())
            .child(
                AppButton::new("verify", text::login::sign_in())
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.verify(cx))),
            )
    }
}

pub(crate) fn render(view: &mut RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let content = match view.phase {
        Phase::LoginEmail => view.render_login_email(cx).into_any_element(),
        Phase::LoginCode => view.render_login_code(cx).into_any_element(),
        Phase::Home => div().into_any_element(),
    };
    let status = view.status.clone();
    let t = tokens(cx);
    let status_color = if status.starts_with("Error") {
        t.blocked.ink
    } else {
        t.muted
    };
    div()
        .size_full()
        .bg(t.main)
        .text_color(t.ink)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(t.space_6)
        .child(
            div()
                .text_size(t.page_title.size)
                .line_height(t.page_title.leading)
                .font_weight(t.page_title.weight)
                .child(text::app::title()),
        )
        .child(content)
        .child(
            div()
                .text_size(t.small.size)
                .line_height(t.small.leading)
                .text_color(status_color)
                .child(status),
        )
}
