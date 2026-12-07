//! Factory Desktop — client lourd en Rust + GPUI Kit (rendu GPU natif, sans moteur web).
//! Le desktop est un simple client de l'API : toute la logique métier vit côté serveur.
//! Toute l'UI passe par `app-design` (seul crate autorisé à toucher gpui-kit, lint xtask).
//! Compile sur macOS, Linux et Windows.

mod api;
mod app;
mod home;
mod session;

use std::sync::Arc;

use app_design::{application, init_app, open_window, AppContext, WindowOptions};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "desktop=debug,reqwest=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("démarrage de Factory Desktop");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?,
    );

    application().run(move |cx| {
        init_app(cx);
        let result = open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| app::RootView::new(window, cx, rt.clone()))
        });
        if let Err(e) = result {
            tracing::error!(error = %e, "impossible d'ouvrir la fenêtre principale");
        }
    });

    Ok(())
}
