//! App shell layout (rules R2/R3): `AppShell` = `AppSidebar` + content, `AppPage` =
//! header (title only) + scrollable content. All styles come from `FxTokens`
//! (the sidebar carries the `border-sidebar` on its right edge).
//!
//! The sidebar has two modes: expanded (icon + label, 224 px) and collapsed
//! "icon mode" (icon only, 56 px), switched by the toggle button in its header.

use std::rc::Rc;

use gpui_kit::{
    div, AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
};

use crate::components::icon::{AppIcon, AppIconName};
use crate::tokens::{tokens, TextToken};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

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

/// Sidebar on the `bg` surface, carrying the `border-sidebar` right border.
/// `collapsed` switches to icon mode (icon-only items, narrower rail).
#[derive(IntoElement)]
pub struct AppSidebar {
    title: SharedString,
    collapsed: bool,
    toggle: Option<ClickHandler>,
    items: Vec<AnyElement>,
}

impl AppSidebar {
    #[must_use]
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            collapsed: false,
            toggle: None,
            items: Vec::new(),
        }
    }

    #[must_use]
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Toggle button in the sidebar header (collapse / expand).
    #[must_use]
    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.toggle = Some(Rc::new(handler));
        self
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
        let width = if self.collapsed {
            t.w_sidebar_collapsed
        } else {
            t.w_sidebar
        };

        let toggle_icon = if self.collapsed {
            AppIconName::PanelLeftOpen
        } else {
            AppIconName::PanelLeftClose
        };
        let toggle = self.toggle.map(|on_click| {
            div()
                .id("sidebar-toggle")
                .h(t.h_control)
                .w(t.h_control)
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.radius_md)
                .cursor_pointer()
                .text_color(t.ink_3)
                .hover(|s| s.bg(t.fill).text_color(t.ink))
                .child(AppIcon::new(toggle_icon).size(t.icon_nav))
                .on_click(move |event: &ClickEvent, window, cx| on_click(event, window, cx))
                .into_any_element()
        });

        let header = if self.collapsed {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(t.space_2)
                .pt(t.space_4)
                .child(toggle.unwrap_or_else(|| div().into_any_element()))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(t.space_7)
                .py(t.space_4)
                .child(text_style(div().id("sidebar-title"), &t.title).child(self.title))
                .child(toggle.unwrap_or_else(|| div().into_any_element()))
                .into_any_element()
        };

        div()
            .w(width)
            .h_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .border_r_1()
            .border_color(t.border_sidebar)
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(t.space_1)
                    .px(if self.collapsed { t.space_2 } else { t.space_3 })
                    .py(t.space_2)
                    .children(self.items),
            )
    }
}

/// Sidebar nav item: icon + label when expanded, icon only (centered) when collapsed.
/// Active = `fill-active` tint, no border.
#[derive(IntoElement)]
pub struct AppNavItem {
    id: ElementId,
    icon: AppIconName,
    label: SharedString,
    active: bool,
    collapsed: bool,
    on_click: Option<ClickHandler>,
}

impl AppNavItem {
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        icon: AppIconName,
        label: impl Into<SharedString>,
        active: bool,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            active,
            collapsed: false,
            on_click: None,
        }
    }

    #[must_use]
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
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
        let icon = AppIcon::new(self.icon).size(t.icon_nav);
        let mut el = div()
            .id(self.id)
            .w_full()
            .h(t.h_control)
            .rounded(t.radius_md)
            .cursor_pointer()
            .flex()
            .flex_row()
            .items_center()
            .gap(t.space_3);
        if self.collapsed {
            el = el.px_0().justify_center().child(icon);
        } else {
            el = el
                .px(t.space_4)
                .child(icon)
                .child(text_style(div().id("nav-label"), &t.body).child(self.label));
        }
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
