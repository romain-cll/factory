//! Factory Desktop — client lourd en Rust + GPUI (rendu GPU natif, sans moteur web).
//! Le desktop est un simple client de l'API : toute la logique métier vit côté serveur.
//! Compile sur macOS, Linux et Windows.

mod api;
mod app;
mod ui;

use gpui::AppContext;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "desktop=debug,reqwest=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("démarrage de Factory Desktop");

    gpui::Application::new().run(|cx| {
        if let Err(e) = cx.open_window(gpui::WindowOptions::default(), |_, cx| {
            cx.new(app::RootView::new)
        }) {
            tracing::error!(error = %e, "impossible d'ouvrir la fenêtre principale");
        }
    });
}
