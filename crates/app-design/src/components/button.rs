//! App button: typed wrapper around `Button` (gpui-kit).

use std::rc::Rc;

use gpui_kit::base::Selectable as _;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::Disableable;
use gpui_kit::{App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AppButtonVariant {
    #[default]
    Default,
    Primary,
    Ghost,
    Danger,
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct AppButton {
    id: ElementId,
    label: SharedString,
    variant: AppButtonVariant,
    disabled: bool,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl AppButton {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: AppButtonVariant::default(),
            disabled: false,
            selected: false,
            on_click: None,
        }
    }

    /// Selected state (e.g. the active provider chip): `fill-active` tint, no border.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    #[must_use]
    pub fn primary(mut self) -> Self {
        self.variant = AppButtonVariant::Primary;
        self
    }

    #[must_use]
    pub fn ghost(mut self) -> Self {
        self.variant = AppButtonVariant::Ghost;
        self
    }

    #[must_use]
    pub fn danger(mut self) -> Self {
        self.variant = AppButtonVariant::Danger;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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

impl RenderOnce for AppButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut button = Button::new(self.id).label(self.label);
        button = match self.variant {
            AppButtonVariant::Default => button,
            AppButtonVariant::Primary => button.primary(),
            AppButtonVariant::Ghost => button.ghost(),
            AppButtonVariant::Danger => button.danger(),
        };
        if self.disabled {
            button = button.disabled(true);
        }
        if self.selected {
            button = button.selected(true);
        }
        if let Some(on_click) = self.on_click {
            button = button.on_click(move |event, window, cx| on_click(event, window, cx));
        }
        button
    }
}
