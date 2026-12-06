//! Label applicatif : texte secondaire aux couleurs du thème.

use gpui_kit::component::ActiveTheme;
use gpui_kit::{div, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window};

#[derive(IntoElement)]
pub struct AppLabel {
    text: SharedString,
}

impl AppLabel {
    #[must_use]
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for AppLabel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(self.text)
    }
}
