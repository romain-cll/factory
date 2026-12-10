//! App shell layout (rules R2/R3): `AppShell` = sidebar (see `sidebar.rs`) +
//! content, `AppPage` = header (title only) + scrollable content. All styles
//! come from `FxTokens`.

use gpui_kit::{
    div, AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use crate::tokens::{tokens, TextToken};

fn text_style(
    el: gpui_kit::Stateful<gpui_kit::Div>,
    t: &TextToken,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    el.text_size(t.size)
        .line_height(t.leading)
        .font_weight(t.weight)
}

/// App shell: sidebar on the left, content filling the rest.
#[derive(IntoElement)]
pub struct AppShell {
    sidebar: AnyElement,
    content: AnyElement,
}

impl AppShell {
    #[must_use]
    pub fn new(sidebar: impl IntoElement, content: impl IntoElement) -> Self {
        Self {
            sidebar: sidebar.into_any_element(),
            content: content.into_any_element(),
        }
    }
}

impl RenderOnce for AppShell {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        div()
            .size_full()
            .flex()
            .flex_row()
            .bg(t.main)
            .text_color(t.ink)
            .child(self.sidebar)
            .child(div().flex_1().h_full().min_w_0().child(self.content))
    }
}

/// Content page: 48px header (optional leading slot + title), then scrollable content.
#[derive(IntoElement)]
pub struct AppPage {
    title: SharedString,
    header_leading: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl AppPage {
    #[must_use]
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            header_leading: None,
            children: Vec::new(),
        }
    }

    /// Element pinned at the left of the page header, before the title.
    #[must_use]
    pub fn header_leading(mut self, leading: impl IntoElement) -> Self {
        self.header_leading = Some(leading.into_any_element());
        self
    }

    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
}

impl RenderOnce for AppPage {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        div()
            .flex_1()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(t.main)
            .child(
                div()
                    .h(t.h_header)
                    .w_full()
                    .px(t.space_8)
                    .flex()
                    .flex_row()
                    .items_center()
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .children(self.header_leading)
                    .child(text_style(div().id("page-title"), &t.title).child(self.title)),
            )
            .child(
                div()
                    .id("page-scroll")
                    .flex_1()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .p(t.space_7)
                            .flex()
                            .flex_col()
                            .gap(t.space_6)
                            .children(self.children),
                    ),
            )
    }
}
