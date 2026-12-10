//! Home screen: signed-in summary (account, counts, last run) + sign out.

use app_design::{div, AppButton, AppLabel, AppPage, Context, IntoElement, ParentElement, Styled};

use crate::app::RootView;
use crate::screens::app;
use crate::text;

pub(crate) fn render(view: &mut RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let t = app(cx).clone();
    let email = RootView::input_value(&view.email, cx);
    let last_run = view.runs.first().map_or_else(
        || text::home::no_run_yet().to_string(),
        |r| text::home::last_run(&r.status, &r.created_at.format("%d/%m %H:%M").to_string()),
    );
    AppPage::new(text::nav::home())
        .header_leading(crate::app::sidebar_toggle(view, cx))
        .child(AppLabel::new(text::home::signed_in_as(&email)))
        .child(
            div()
                .text_size(t.body.size)
                .line_height(t.body.leading)
                .text_color(t.ink_2)
                .child(text::home::agents_count(view.agents.len())),
        )
        .child(
            div()
                .text_size(t.body.size)
                .line_height(t.body.leading)
                .text_color(t.ink_2)
                .child(text::home::keys_count(view.secrets.len())),
        )
        .child(
            div()
                .text_size(t.body.size)
                .line_height(t.body.leading)
                .text_color(t.muted)
                .child(last_run),
        )
        .child(
            AppButton::new("logout", text::home::sign_out())
                .ghost()
                .on_click(cx.listener(|this, _event, _window, cx| this.logout(cx))),
        )
}
