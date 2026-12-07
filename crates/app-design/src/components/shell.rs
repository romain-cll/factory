//! App shell layout (rules R2/R3): `AppShell` = `AppSidebar` + content, `AppPage` =
//! header (title only) + scrollable content. All styles come from `FxTokens`
//! (the sidebar carries the `border-sidebar` on its right edge).

use std::rc::Rc;

use gpui_kit::{
    div, AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
};

use crate::tokens::{tokens, TextToken};

type NavHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn text_style(
    el: gpui_kit::Stateful<gpui_kit::Div>,
    t: &TextToken,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    el.text_size(t.size)
        .line_height(t.leading)
        .font_weight(t.weight)
}

/// App shell: fixed sidebar on the left, content filling the rest.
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
            .child(div().flex_1().h_full().child(self.content))
    }
}

/// Sidebar on the `bg` surface, carrying the `border-sidebar` right border.
#[derive(IntoElement)]
pub struct AppSidebar {
    title: SharedString,
    items: Vec<AnyElement>,
}

impl AppSidebar {
    #[must_use]
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            items: Vec::new(),
        }
    }

    #[must_use]
    pub fn item(mut self, item: AppNavItem) -> Self {
        self.items.push(item.into_any_element());
        self
    }
}

impl RenderOnce for AppSidebar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        div()
            .w(t.w_sidebar)
            .h_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .border_r_1()
            .border_color(t.border_sidebar)
            .child(
                div()
                    .px(t.space_7)
                    .py(t.space_6)
                    .child(text_style(div().id("sidebar-title"), &t.title).child(self.title)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(t.space_1)
                    .px(t.space_3)
                    .py(t.space_2)
                    .children(self.items),
            )
    }
}

/// Sidebar nav item: active = `fill-active` tint, no border.
#[derive(IntoElement)]
pub struct AppNavItem {
    id: ElementId,
    label: SharedString,
    active: bool,
    on_click: Option<NavHandler>,
}

impl AppNavItem {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            active,
            on_click: None,
        }
    }

    #[must_use]
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for AppNavItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let mut el = div()
            .id(self.id)
            .w_full()
            .h(t.h_control)
            .px(t.space_4)
            .flex()
            .flex_row()
            .items_center()
            .rounded(t.radius_md)
            .cursor_pointer()
            .child(text_style(div().id("nav-label"), &t.body).child(self.label));
        if self.active {
            el = el.bg(t.fill_active).text_color(t.ink);
        } else {
            el = el.text_color(t.ink_3).hover(|s| s.bg(t.fill));
        }
        if let Some(on_click) = self.on_click {
            el = el.on_click(move |event: &ClickEvent, window, cx| on_click(event, window, cx));
        }
        el
    }
}

/// Content page: 48px header with the title only, then scrollable content.
#[derive(IntoElement)]
pub struct AppPage {
    title: SharedString,
    children: Vec<AnyElement>,
}

impl AppPage {
    #[must_use]
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            children: Vec::new(),
        }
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
