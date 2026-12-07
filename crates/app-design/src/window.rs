//! Main window geometry: windowed (never fullscreen), 1280x800 centered, min 960x600.
//!
//! Window size is physical screen geometry, so `px` is a documented exception to the
//! rem rule here (physical boundary), not a layout value.

use gpui_kit::{px, size, App, WindowBounds, WindowOptions};

/// Window options for the Factory desktop app.
#[must_use]
pub fn app_window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(
            None,
            size(px(1280.0), px(800.0)),
            cx,
        )),
        window_min_size: Some(size(px(960.0), px(600.0))),
        is_resizable: true,
        ..Default::default()
    }
}
