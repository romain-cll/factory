//! Petits composants UI GPUI réutilisables.

use gpui::{div, px, IntoElement, ParentElement, Styled};

pub fn placeholder(text: &str) -> impl IntoElement {
    div()
        .text_size(px(14.0))
        .text_color(gpui::rgb(0x88_8888))
        .child(text.to_string())
}
