//! App dropdown menu: typed wrapper around gpui-kit's `DropdownButton`
//! (a `Button` trigger with chevron + `Popover`/`PopupMenu` content).
//! Screens only see `AppMenu` — never gpui-kit types.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants, DropdownButton};
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::{App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Styled, Window};

type ItemHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

struct AppMenuItem {
    label: SharedString,
    checked: bool,
    handler: ItemHandler,
}

/// A dropdown menu: ghost button trigger (chevron included) opening a popover menu.
#[derive(IntoElement)]
pub struct AppMenu {
    id: ElementId,
    label: SharedString,
    items: Vec<AppMenuItem>,
}

impl AppMenu {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            items: Vec::new(),
        }
    }

    #[must_use]
    pub fn item(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.items.push(AppMenuItem {
            label: label.into(),
            checked: false,
            handler: Rc::new(handler),
        });
        self
    }

    #[must_use]
    pub fn checked_item(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.items.push(AppMenuItem {
            label: label.into(),
            checked: true,
            handler: Rc::new(handler),
        });
        self
    }
}

impl RenderOnce for AppMenu {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let items = self.items;
        DropdownButton::new(self.id.clone())
            .button(Button::new(self.id).label(self.label).ghost().w_full())
            .dropdown_menu(move |menu, _window, _cx| {
                let mut menu = menu;
                for item in &items {
                    let handler = item.handler.clone();
                    let mut menu_item = PopupMenuItem::new(item.label.clone()).on_click(
                        move |event, window, cx| {
                            handler(event, window, cx);
                        },
                    );
                    if item.checked {
                        menu_item = menu_item.checked(true);
                    }
                    menu = menu.item(menu_item);
                }
                menu
            })
    }
}
