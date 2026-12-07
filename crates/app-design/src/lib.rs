//! Factory Desktop design system.
//!
//! The only workspace crate allowed to import `gpui_kit` (rule R1, enforced by the
//! xtask linter): screens only import `app_design`. GPUI layout primitives are
//! re-exported here; `px` / `rgb` / `rgba` deliberately are not (rule R4): colors via
//! `cx.theme()`, sizes via the rem helpers (`gap_2()`, `text_sm()`, `p_4()`…), `px`
//! reserved for documented physical boundaries.

mod components;
mod theme;

pub use components::{AppButton, AppButtonVariant, AppInput, AppInputEvent, AppLabel};
pub use theme::init_app;

pub use gpui_kit::component::ActiveTheme;
pub use gpui_kit::prelude::*;
pub use gpui_kit::{
    application, div, open_window, AnyElement, App, AppContext, ClickEvent, ElementId, Entity,
    FocusHandle, FontWeight, SharedString, Subscription, WeakEntity, Window, WindowOptions,
};
