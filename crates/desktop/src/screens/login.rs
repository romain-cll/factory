//! Onboarding screen: email → OTP code → username (first login only), with a
//! Terms / Privacy footer.

use app_design::{
    div, rem, tokens, AnyElement, AppButton, AppIcon, AppIconName, AppLabel, Context,
    FluentBuilder, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
};

use crate::app::{Phase, RootView, UsernameCheck};
use crate::text;

impl RootView {
    fn render_logo(cx: &mut Context<Self>) -> impl IntoElement {
        let (radius, accent, on_accent) = {
            let t = tokens(cx);
            (t.radius_lg, t.accent, t.on_accent)
        };
        div()
            .size(rem(40.0))
            .rounded(radius)
            .bg(accent)
            .flex()
            .items_center()
            .justify_center()
            .text_color(on_accent)
            .child(AppIcon::new(AppIconName::Logo).size(rem(20.0)))
    }

    fn render_login_email(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let (page_title, small, muted) = {
            let t = tokens(cx);
            (t.page_title, t.small, t.muted)
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .w_96()
            .child(Self::render_logo(cx))
            .child(
                div()
                    .text_size(page_title.size)
                    .line_height(page_title.leading)
                    .font_weight(page_title.weight)
                    .child(text::login::title()),
            )
            .child(
                div()
                    .text_size(small.size)
                    .line_height(small.leading)
                    .text_color(muted)
                    .child(text::login::subtitle()),
            )
            .child(self.email.clone())
            .child(
                div().w_full().child(
                    AppButton::new("send-code", text::login::continue_button())
                        .primary()
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _event, _window, cx| this.send_code(cx))),
                ),
            )
    }

    fn render_login_code(
        &mut self,
        cx: &mut Context<Self>,
        focused: Option<&FocusHandle>,
    ) -> impl IntoElement {
        let (page_title, small, muted, title, accent, border_input, radius_input, focus_ring) = {
            let t = tokens(cx);
            (
                t.page_title,
                t.small,
                t.muted,
                t.title,
                t.accent,
                t.border_input,
                t.radius_input,
                t.focus_ring.clone(),
            )
        };
        let email = Self::input_value(&self.email, cx);
        let digits: Vec<_> = self
            .code_digits
            .iter()
            .map(|d| {
                let is_focused = focused
                    .as_ref()
                    .is_some_and(|f| *f == &d.read(cx).focus_handle(cx));
                let border = if is_focused { accent } else { border_input };
                div()
                    .w(rem(44.0))
                    .h(rem(52.0))
                    .rounded(radius_input)
                    .border_1()
                    .border_color(border)
                    .when(is_focused, |this| this.shadow(focus_ring.clone()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(title.size)
                    .child(d.clone())
            })
            .collect();
        let resend = if self.resend_in > 0 {
            div()
                .text_size(small.size)
                .line_height(small.leading)
                .text_color(muted)
                .child(AppLabel::new(text::login::resend_in(self.resend_in)))
                .into_any_element()
        } else {
            AppButton::new("resend", text::login::resend_now())
                .ghost()
                .disabled(self.busy)
                .on_click(cx.listener(|this, _event, _window, cx| this.resend_code(cx)))
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .w_96()
            .child(
                div().w_full().flex().child(
                    AppButton::new("back", text::login::back())
                        .ghost()
                        .on_click(cx.listener(|this, _event, _window, cx| this.back(cx))),
                ),
            )
            .child(Self::render_logo(cx))
            .child(
                div()
                    .text_size(page_title.size)
                    .line_height(page_title.leading)
                    .font_weight(page_title.weight)
                    .child(text::login::check_email_title()),
            )
            .child(
                div()
                    .text_size(small.size)
                    .line_height(small.leading)
                    .text_color(muted)
                    .child(text::login::code_sent_to(&email)),
            )
            .child(div().flex().gap_2().children(digits))
            .child(
                div()
                    .text_size(small.size)
                    .line_height(small.leading)
                    .child(resend),
            )
    }

    fn render_login_username(
        &mut self,
        cx: &mut Context<Self>,
        focused: Option<&FocusHandle>,
    ) -> impl IntoElement {
        let (page_title, small, muted, accent, radius_input, border_input, space_3, focus_ring) = {
            let t = tokens(cx);
            (
                t.page_title,
                t.small,
                t.muted,
                t.accent,
                t.radius_input,
                t.border_input,
                t.space_3,
                t.focus_ring.clone(),
            )
        };
        let username_focused = focused
            .as_ref()
            .is_some_and(|f| *f == &self.username.read(cx).focus_handle(cx));
        let border = if username_focused {
            accent
        } else {
            border_input
        };
        let badge = username_badge(self.username_check, cx);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .w_96()
            .child(
                div().w_full().flex().child(
                    AppButton::new("back", text::login::back())
                        .ghost()
                        .on_click(cx.listener(|this, _event, _window, cx| this.back(cx))),
                ),
            )
            .child(Self::render_logo(cx))
            .child(
                div()
                    .text_size(page_title.size)
                    .line_height(page_title.leading)
                    .font_weight(page_title.weight)
                    .child(text::login::choose_username_title()),
            )
            .child(
                div()
                    .text_size(small.size)
                    .line_height(small.leading)
                    .text_color(muted)
                    .child(text::login::choose_username_subtitle()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .rounded(radius_input)
                    .border_1()
                    .border_color(border)
                    .when(username_focused, |this| this.shadow(focus_ring.clone()))
                    .px(space_3)
                    .child(div().text_color(muted).child("@"))
                    .child(self.username.clone())
                    .child(div().ml_auto().child(badge)),
            )
            .child(
                div().w_full().child(
                    AppButton::new("create-account", text::login::create_account())
                        .primary()
                        .disabled(
                            self.busy || !matches!(self.username_check, UsernameCheck::Available),
                        )
                        .on_click(cx.listener(|this, _event, _window, cx| this.verify(cx))),
                ),
            )
    }
}

fn username_badge(check: UsernameCheck, cx: &mut Context<RootView>) -> AnyElement {
    let t = tokens(cx);
    let small = t.small.size;
    let done_ink = t.done.ink;
    let blocked_ink = t.blocked.ink;
    match check {
        UsernameCheck::Available => div()
            .flex()
            .items_center()
            .gap_1()
            .text_size(small)
            .text_color(done_ink)
            .child(AppIcon::new(AppIconName::Check).size(rem(12.0)))
            .child(text::login::username_available())
            .into_any_element(),
        UsernameCheck::Taken => div()
            .flex()
            .items_center()
            .gap_1()
            .text_size(small)
            .text_color(blocked_ink)
            .child(AppIcon::new(AppIconName::X).size(rem(12.0)))
            .child(text::login::username_taken())
            .into_any_element(),
        UsernameCheck::Invalid => div()
            .text_size(small)
            .text_color(blocked_ink)
            .child(text::login::username_invalid())
            .into_any_element(),
        UsernameCheck::Idle | UsernameCheck::Checking => div().into_any_element(),
    }
}

fn footer_link(
    id: &'static str,
    label: &'static str,
    url: &'static str,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let t = tokens(cx);
    div()
        .id(id)
        .text_size(t.small.size)
        .line_height(t.small.leading)
        .text_color(t.link)
        .underline()
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |_this, _event, _window, cx| cx.open_url(url)))
}

pub(crate) fn render(
    view: &mut RootView,
    focused: Option<&FocusHandle>,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let content = match view.phase {
        Phase::LoginEmail => view.render_login_email(cx).into_any_element(),
        Phase::LoginCode => view.render_login_code(cx, focused).into_any_element(),
        Phase::LoginUsername => view.render_login_username(cx, focused).into_any_element(),
        Phase::Home => div().into_any_element(),
    };
    let t = tokens(cx);
    div()
        .size_full()
        .bg(t.main)
        .text_color(t.ink)
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(t.space_6)
                .child(content),
        )
        .child(
            div()
                .w_full()
                .py(t.space_3)
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .text_color(t.muted)
                .child(footer_link(
                    "link-terms",
                    text::login::terms_link(),
                    text::login::TERMS_URL,
                    cx,
                ))
                .child(div().child("·"))
                .child(footer_link(
                    "link-privacy",
                    text::login::privacy_link(),
                    text::login::PRIVACY_URL,
                    cx,
                )),
        )
}
