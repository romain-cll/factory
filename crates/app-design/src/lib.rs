//! Factory Desktop design system.
//!
//! The only workspace crate allowed to import `gpui_kit` (rule R1, enforced by the
//! xtask linter): screens only import `app_design`. GPUI layout primitives are
//! re-exported here; `px` / `rgb` / `rgba` deliberately are not (rule R4): colors via
//! `cx.theme()` or [`tokens`], sizes via the rem helpers (`gap_2()`, `text_sm()`,
//! `p_4()`…) or [`rem`], `px` reserved for documented physical boundaries.

mod components;
mod menus;
mod theme;
mod tokens;
mod window;

pub use components::{
    sidebar_icon, AppButton, AppButtonVariant, AppIcon, AppIconName, AppInput, AppInputEvent,
    AppLabel, AppMenu, AppOtpEvent, AppOtpInput, AppPage, AppSelect, AppSelectState, AppShell,
    AppSidebar, AppSidebarGroup, AppSidebarHeader, AppSidebarMenu, AppSidebarMenuItem,
    AppSidebarToggle,
};
pub use menus::init_menus;
pub use theme::init_app;
pub use tokens::{rem, tokens, FxTokens, StatusToken, TextToken, BASE_FONT_SIZE};
pub use window::app_window_options;

pub use gpui_kit::component::ActiveTheme;
pub use gpui_kit::prelude::*;
pub use gpui_kit::{
    div, open_window, AnyElement, App, AppContext, ClickEvent, ElementId, Entity, FocusHandle,
    FontWeight, SharedString, Subscription, WeakEntity, Window, WindowOptions,
};

/// The gpui-kit application, preconfigured with the bundled Lucide icon assets
/// (`AllAssets`) so `AppIcon` resolves without any system dependency.
#[must_use]
pub fn application() -> gpui_kit::Application {
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets)
}
