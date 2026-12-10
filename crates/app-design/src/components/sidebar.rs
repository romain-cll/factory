//! App sidebar (rules R1/R2): thin, token-sized wrappers over gpui-kit's
//! shadcn-style sidebar primitives (`Sidebar`, `SidebarHeader`, `SidebarGroup`,
//! `SidebarMenu`, `SidebarMenuItem`, `SidebarToggleButton`). Screens compose
//! these `App*` types only — never the gpui-kit types directly.
//!
//! Structure (Slack-like): a header (workspace selector + toggle), then groups.
//! A group holds menus; a menu holds items; an item with `children` +
//! `click_to_toggle` is a collapsible category row (it never navigates, it only
//! opens/closes its submenu).

use std::rc::Rc;

use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::sidebar::{
    Sidebar as KitSidebar, SidebarGroup as KitSidebarGroup, SidebarHeader as KitSidebarHeader,
    SidebarMenu as KitSidebarMenu, SidebarMenuItem as KitSidebarMenuItem,
    SidebarToggleButton as KitSidebarToggleButton,
};
use gpui_kit::component::Icon;
use gpui_kit::{
    App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window,
};

use crate::components::icon::AppIconName;
use crate::tokens::tokens;

/// A sidebar menu item (leaf) or category row (with `children` + `click_to_toggle`).
pub type AppSidebarMenuItem = KitSidebarMenuItem;
/// A menu: the list of items inside a group.
pub type AppSidebarMenu = KitSidebarMenu;
/// A labeled section of the sidebar containing menus.
pub type AppSidebarGroup = KitSidebarGroup<AppSidebarMenu>;
/// The collapse/expand button.
pub type AppSidebarToggle = KitSidebarToggleButton;

type MenuItemHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

struct HeaderMenuItem {
    label: SharedString,
    checked: bool,
    handler: MenuItemHandler,
}

/// The sidebar header container: content children plus an optional dropdown
/// menu (the doc's "interactive header with popup menu" pattern — the whole
/// header is the trigger). Menu items are plain labels + handlers, never
/// gpui-kit menu types.
#[derive(IntoElement)]
pub struct AppSidebarHeader {
    inner: KitSidebarHeader,
    menu_items: Vec<HeaderMenuItem>,
}

impl AppSidebarHeader {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: KitSidebarHeader::new(),
            menu_items: Vec::new(),
        }
    }

    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.inner = self.inner.child(child);
        self
    }

    /// Adds a dropdown menu to the header, opened by clicking anywhere on it.
    #[must_use]
    pub fn menu_item(
        mut self,
        label: impl Into<SharedString>,
        checked: bool,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu_items.push(HeaderMenuItem {
            label: label.into(),
            checked,
            handler: Rc::new(handler),
        });
        self
    }
}

impl Default for AppSidebarHeader {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for AppSidebarHeader {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let items = self.menu_items;
        self.inner.dropdown_menu(move |menu, window, cx| {
            let mut menu = menu.min_w(tokens(cx).w_sidebar.to_pixels(window.rem_size()));
            for item in &items {
                let handler = item.handler.clone();
                let mut menu_item =
                    PopupMenuItem::new(item.label.clone()).on_click(move |event, window, cx| {
                        handler(event, window, cx);
                    });
                if item.checked {
                    menu_item = menu_item.checked(true);
                }
                menu = menu.item(menu_item);
            }
            menu
        })
    }
}

/// The gpui-kit `Icon` for a menu item, from the typed app icon set.
#[must_use]
pub fn sidebar_icon(name: AppIconName) -> Icon {
    name.kit_icon()
}

/// The app sidebar shell: header + groups (+ optional footer), expanded width
/// from the tokens, collapsible to icon rail.
#[derive(IntoElement)]
pub struct AppSidebar {
    inner: KitSidebar<AppSidebarGroup>,
}

impl AppSidebar {
    #[must_use]
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            inner: KitSidebar::new(id),
        }
    }

    #[must_use]
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.inner = self.inner.collapsed(collapsed);
        self
    }

    #[must_use]
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.inner = self.inner.header(header);
        self
    }

    #[must_use]
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.inner = self.inner.footer(footer);
        self
    }

    #[must_use]
    pub fn child(mut self, child: AppSidebarGroup) -> Self {
        self.inner = self.inner.child(child);
        self
    }

    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = AppSidebarGroup>) -> Self {
        self.inner = self.inner.children(children);
        self
    }
}

impl RenderOnce for AppSidebar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        self.inner.w(t.w_sidebar)
    }
}
