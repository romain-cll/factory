//! Factory API — Axum + Tokio server, runs on macOS / Linux / Windows.
//! Can run embedded in the desktop app or standalone (Docker / VPS).

mod auth;
mod config;
mod db;
mod handlers;
mod membership;
mod messages;
mod middleware;
mod models;
mod modules;
mod queue;
mod routes;
mod sessions;
mod settings;
mod tools;
mod ws;

use std::net::SocketAddr;

use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "api=debug,tower_http=debug,sqlx=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    let cfg = config::Config::load()?;
    tracing::info!(host = %cfg.host, port = cfg.port, "configuration loaded");

    tracing::info!(
        teams_active = modules::teams_active(),
        enterprise_active = modules::enterprise_active(),
        "feature flags loaded (no license issued = everything free)"
    );

    let pool = db::connect(&cfg.database_url).await?;
    tracing::info!("Postgres pool ready");

    sqlx::migrate!("../../migrations").run(&pool).await?;
    tracing::info!("migrations applied (core < 1000, business >= 1000)");

    let access_secret = std::env::var("FACTORY_ACCESS_TOKEN_SECRET")
        .unwrap_or_else(|_| "dev-only-access-secret-change-me".to_string());
    let hash_pepper = std::env::var("FACTORY_HASH_PEPPER")
        .unwrap_or_else(|_| "dev-only-pepper-change-me".to_string());
    let master_key_hex = std::env::var("FACTORY_SECRETS_MASTER_KEY").unwrap_or_else(|_| {
        tracing::warn!(
            "FACTORY_SECRETS_MASTER_KEY missing: dev master key, do not use in production"
        );
        "0".repeat(64)
    });
    let master_key = shared::crypto::MasterKey::from_hex(&master_key_hex)?;

    let reconciled = sessions::reconcile(&pool, None).await?;
    tracing::info!(
        sessions = reconciled,
        "restart reconciliation: in-flight sessions marked failed"
    );

    let email_sender = build_email_sender();

    let shadow_queue = shadow_queue_from_env(&pool).await;
    let lease = sessions::Lease::from_env();
    tracing::info!(
        lease_owner = %lease.owner,
        ttl_secs = lease.ttl.num_seconds(),
        heartbeat_secs = lease.heartbeat.num_seconds(),
        "execution lease loaded"
    );
    let app = routes::router(
        pool,
        email_sender,
        access_secret,
        hash_pepper,
        master_key,
        shadow_queue,
        lease,
    );

    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port).parse()?;
    tracing::info!(%addr, "Factory API started");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

fn build_email_sender() -> std::sync::Arc<dyn auth::EmailSender> {
    if let Ok(key) = std::env::var("RESEND_API_KEY") {
        let from = std::env::var("RESEND_FROM")
            .unwrap_or_else(|_| "Factory <login@localhost>".to_string());
        let to_override = std::env::var("RESEND_TO_OVERRIDE").ok();
        std::sync::Arc::new(auth::ResendSender::new(key, from, to_override))
    } else {
        tracing::warn!("RESEND_API_KEY missing: OTPs are not sent (log mode)");
        std::sync::Arc::new(auth::LogSender)
    }
}

/// The durable queue every wake is also enqueued to when `FACTORY_QUEUE_SHADOW`
/// names one (`pgmq`), while the in-process path keeps executing (roadmap step 2,
/// shadow mode; read like the other single-underscore `FACTORY_*` flags, the
/// config crate only collects the double-underscore ones). Best-effort
/// infrastructure: a Postgres that refuses the extension never prevents the API
/// from starting — the shadow enqueues then fail, traced, without effect.
async fn shadow_queue_from_env(pool: &sqlx::PgPool) -> Option<queue::Pgmq> {
    match std::env::var("FACTORY_QUEUE_SHADOW").as_deref() {
        Ok("pgmq") => {
            match queue::ensure_pgmq(pool).await {
                Ok(()) => tracing::info!(queue = queue::QUEUE, "pgmq shadow queue ready"),
                Err(error) => tracing::warn!(
                    %error,
                    "pgmq shadow setup failed; shadow enqueues will fail, traced, without effect"
                ),
            }
            Some(queue::Pgmq::new(pool.clone()))
        }
        Ok(other) => {
            tracing::warn!(value = %other, "unknown FACTORY_QUEUE_SHADOW value; shadow mode is off");
            None
        }
        Err(_) => None,
    }
}
