//! Factory Desktop — heavy Rust client + GPUI Kit (native GPU rendering, no web engine).
//! The desktop is a thin client of the API: all business logic lives server-side.
//! All UI goes through `app-design` (the only crate allowed to touch gpui-kit, xtask lint).
//! Builds on macOS, Linux and Windows.

mod api;
mod app;
mod screens;
mod session;
mod text;
mod ws;

use std::sync::Arc;

use app_design::{app_window_options, application, init_app, init_menus, open_window, AppContext};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "desktop=debug,reqwest=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("Factory Desktop starting up");

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?,
    );

    application().run(move |cx| {
        init_app(cx);
        init_menus(cx);
        let result = open_window(app_window_options(cx), cx, |window, cx| {
            cx.new(|cx| app::RootView::new(window, cx, rt.clone()))
        });
        if let Err(e) = result {
            tracing::error!(error = %e, "could not open the main window");
        }
    });

    Ok(())
}
