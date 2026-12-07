//! App icon: typed wrapper around the gpui-kit Lucide catalog (rule R2).
//! Screens pick from `AppIconName` only — the 1800-icon catalog stays behind
//! app-design, and sizes come from the tokens.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable;
use gpui_kit::{IntoElement, Pixels, RenderOnce, Styled, Window};

use crate::tokens::rem;

/// Icons used by the app shell (Lucide names behind a stable, typed API).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppIconName {
    House,
    Bot,
    Cpu,
    KeyRound,
    PanelLeftClose,
    PanelLeftOpen,
}

impl AppIconName {
    fn lucide(self) -> IconName {
        match self {
            AppIconName::House => IconName::House,
            AppIconName::Bot => IconName::Bot,
            AppIconName::Cpu => IconName::Cpu,
            AppIconName::KeyRound => IconName::KeyRound,
            AppIconName::PanelLeftClose => IconName::PanelLeftClose,
            AppIconName::PanelLeftOpen => IconName::PanelLeftOpen,
        }
    }
}

/// A Lucide icon at a token size (default: nav icon, 15 px at base 14).
#[derive(IntoElement)]
pub struct AppIcon {
    name: AppIconName,
    size: Pixels,
}

impl AppIcon {
    #[must_use]
    pub fn new(name: AppIconName) -> Self {
        Self {
            name,
            size: rem(15.0),
        }
    }

    #[must_use]
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for AppIcon {
    fn render(self, _window: &mut Window, _cx: &mut gpui_kit::App) -> impl IntoElement {
        Icon::from(self.name.lucide())
            .with_size(self.size)
            .flex_shrink_0()
    }
}
