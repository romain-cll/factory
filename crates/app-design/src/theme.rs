//! Initialisation du thème, une fois au démarrage de l'application.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{px, App};

/// Initialise GPUI Kit puis applique le thème Factory (sombre, fonte de base 14 px,
/// qui ancre toute l'échelle `rem` de la fenêtre). À appeler dans `Application::run`,
/// avant d'ouvrir la moindre fenêtre.
pub fn init_app(cx: &mut App) {
    gpui_kit::init(cx);
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.font_size = px(14.0);
    });
}
