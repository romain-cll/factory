//! App icon: typed wrapper around the gpui-kit Lucide catalog (rule R2).
//! Screens pick from `AppIconName` only — the 1800-icon catalog stays behind
//! app-design, and sizes come from the tokens.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable;
use gpui_kit::{AbsoluteLength, IntoElement, RenderOnce, Styled, Window};

use crate::tokens::rem;

/// Icons used by the app shell (Lucide names behind a stable, typed API).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppIconName {
    House,
    Hash,
    Bot,
    Cpu,
    KeyRound,
    PanelLeftClose,
    PanelLeftOpen,
    Logo,
    ArrowLeft,
    Check,
    X,
    Folder,
    ChevronsUpDown,
}

impl AppIconName {
    fn lucide(self) -> IconName {
        match self {
            AppIconName::House => IconName::House,
            AppIconName::Hash => IconName::Hash,
            AppIconName::Bot => IconName::Bot,
            AppIconName::Cpu => IconName::Cpu,
            AppIconName::KeyRound => IconName::KeyRound,
            AppIconName::PanelLeftClose => IconName::PanelLeftClose,
            AppIconName::PanelLeftOpen => IconName::PanelLeftOpen,
            AppIconName::Logo => IconName::ChartColumn,
            AppIconName::ArrowLeft => IconName::ArrowLeft,
            AppIconName::Check => IconName::Check,
            AppIconName::X => IconName::X,
            AppIconName::Folder => IconName::Folder,
            AppIconName::ChevronsUpDown => IconName::ChevronsUpDown,
        }
    }

    /// The gpui-kit icon for sidebar menu items (screens never touch `Icon`).
    pub(crate) fn kit_icon(self) -> Icon {
        Icon::from(self.lucide())
    }
}

/// A Lucide icon at a token size (default: nav icon, 15 px at base 14).
#[derive(IntoElement)]
pub struct AppIcon {
    name: AppIconName,
    size: AbsoluteLength,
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
    pub fn size(mut self, size: AbsoluteLength) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for AppIcon {
    fn render(self, window: &mut Window, _cx: &mut gpui_kit::App) -> impl IntoElement {
        let size_px = match self.size {
            AbsoluteLength::Pixels(p) => p,
            AbsoluteLength::Rems(r) => r.to_pixels(window.rem_size()),
        };
        Icon::from(self.name.lucide())
            .with_size(size_px)
            .flex_shrink_0()
    }
}
