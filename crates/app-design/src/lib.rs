//! Design system de Factory Desktop.
//!
//! Seul crate du workspace autorisé à importer `gpui_kit` (règle R1, appliquée par le
//! linter xtask) : les écrans n'importent que `app_design`. Les primitives de layout
//! GPUI sont réexportées ici ; `px` / `rgb` / `rgba` ne le sont volontairement pas
//! (règle R4) : couleurs via `cx.theme()`, tailles via les helpers rem (`gap_2()`,
//! `text_sm()`, `p_4()`…), `px` réservé aux frontières physiques documentées.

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
