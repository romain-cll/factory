//! Vue racine de l'application.

use gpui::{div, prelude::*, px, rgb, Context, Render, Window};

use crate::ui;

pub struct RootView;

impl RootView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let api = crate::api::ApiClient::new("http://127.0.0.1:8080");
        cx.spawn(async move |_this, _cx| match api.health().await {
            Ok(h) => tracing::info!(status = %h.status, version = %h.version, "API connectée"),
            Err(e) => tracing::warn!(error = %e, "API injoignable"),
        })
        .detach();

        Self
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x1a_1a1a))
            .text_color(rgb(0xf0_f0f0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("Factory"),
            )
            .child(ui::placeholder("Accueil — « À traiter » à venir"))
    }
}
