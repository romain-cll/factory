//! Theme initialization, once at application startup.

use std::borrow::Cow;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::App;

use crate::tokens::FxTokens;

/// Initializes GPUI Kit, registers the bundled fonts, then applies the Factory
/// light theme (`FxTokens` global + gpui-kit base semantics + `14 px` base font, which
/// anchors the window's whole `rem` scale). Call it in `Application::run`, before
/// opening any window.
pub fn init_app(cx: &mut App) {
    gpui_kit::init(cx);
    register_fonts(cx);
    Theme::change(ThemeMode::Light, None, cx);
    FxTokens::light().install(cx);
}

/// Bundled fonts (`Inter` + `JetBrains Mono`, OFL — see assets/fonts), embedded at
/// compile time so the UI never depends on what the OS has installed. On failure
/// we log and keep the system-font fallback: a missing bundled font must never
/// crash text layout.
fn register_fonts(cx: &mut App) {
    let fonts = vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/Inter[opsz,wght].ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono[wght].ttf").as_slice()),
    ];
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        tracing::error!("bundled fonts failed to load, falling back to system fonts: {e}");
    }
}
