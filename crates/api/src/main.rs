//! Factory API — Axum + Tokio server, runs on macOS / Linux / Windows.
//! Can run embedded in the desktop app or standalone (Docker / VPS).
//!
//! One binary, two roles (docs/architecture-execution.md, D2): the **api** role
//! serves HTTP/WS and enqueues wakes, the **worker** role dequeues them and runs
//! the executions. `FACTORY_ROLE=api|worker|all` selects the roles of the
//! process; the default `all` runs both, which is the solo one-command
//! deployment, unchanged end-to-end. Each role also runs its LISTEN loop
//! ([`notify`], D8): the api role fans worker-originated WS events out to its
//! rooms, the worker role receives stops.

mod auth;
mod config;
mod db;
mod handlers;
mod membership;
mod messages;
mod middleware;
mod models;
mod modules;
mod notify;
mod queue;
mod routes;
mod sessions;
mod settings;
mod tools;
mod worker;
mod ws;

use std::net::SocketAddr;

use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

/// The roles one process can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Api,
    Worker,
    All,
}

impl Role {
    /// `FACTORY_ROLE=api|worker|all`, read like the other single-underscore
    /// `FACTORY_*` flags (the config crate only collects the double-underscore
    /// ones). Unset or unknown values run both roles with a warning: the solo
    /// default must keep working.
    fn from_env() -> Self {
        match std::env::var("FACTORY_ROLE").as_deref() {
            Ok("api") => Self::Api,
            Ok("worker") => Self::Worker,
            Ok("all") | Err(_) => Self::All,
            Ok(other) => {
                tracing::warn!(value = %other, "unknown FACTORY_ROLE; running both roles");
                Self::All
            }
        }
    }
}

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
    let role = Role::from_env();
    tracing::info!(host = %cfg.host, port = cfg.port, ?role, "configuration loaded");

    tracing::info!(
        teams_active = modules::teams_active(),
        enterprise_active = modules::enterprise_active(),
        "feature flags loaded (no license issued = everything free)"
    );

    let pool = db::connect(&cfg.database_url).await?;
    tracing::info!("Postgres pool ready");

    sqlx::migrate!("../../migrations").run(&pool).await?;
    tracing::info!("migrations applied (core < 1000, business >= 1000)");

    queue::ensure_pgmq(&pool, queue::QUEUE).await?;
    tracing::info!(queue = queue::QUEUE, "the durable wake queue is ready");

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
        "restart reconciliation: orphaned executions failed, fresh leases left to their workers"
    );

    let email_sender = build_email_sender();

    let lease = sessions::Lease::from_env();
    tracing::info!(
        lease_owner = %lease.owner,
        ttl_secs = lease.ttl.num_seconds(),
        heartbeat_secs = lease.heartbeat.num_seconds(),
        "execution lease loaded"
    );

    let state = routes::AppState {
        pool,
        email_sender,
        access_secret,
        hash_pepper,
        master_key,
        gateway: models::Gateway::new(),
        ws_hub: ws::WsHub::default(),
        aborts: sessions::Aborts::default(),
        lease,
        queue: queue::QUEUE.to_string(),
    };

    match role {
        Role::Api => {
            tokio::spawn(notify::listen_ws(state.clone()));
            serve(&cfg, state).await?;
        }
        Role::Worker => {
            tokio::spawn(notify::listen_stops(state.clone()));
            worker::run(state, worker::WorkerConfig::from_env()).await?;
        }
        Role::All => {
            tokio::spawn(notify::listen_stops(state.clone()));
            tokio::spawn(notify::listen_ws(state.clone()));
            let worker_state = state.clone();
            tokio::spawn(async move {
                if let Err(error) =
                    worker::run(worker_state, worker::WorkerConfig::from_env()).await
                {
                    tracing::error!(error = %error, "the worker loop stopped");
                }
            });
            serve(&cfg, state).await?;
        }
    }

    Ok(())
}

async fn serve(cfg: &config::Config, state: routes::AppState) -> anyhow::Result<()> {
    let app = routes::router(state);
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
