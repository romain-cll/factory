//! Theme initialization, once at application startup.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{px, App};

/// Initializes GPUI Kit then applies the Factory theme (dark, 14 px base font,
/// which anchors the window's whole `rem` scale). Call it in `Application::run`,
/// before opening any window.
pub fn init_app(cx: &mut App) {
    gpui_kit::init(cx);
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.font_size = px(14.0);
    });
}
