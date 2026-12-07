//! Définition du router Axum.

use std::sync::Arc;

use axum::{
    middleware,
    routing::{get, post},
    Router,
};
use sqlx::PgPool;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use shared::crypto::MasterKey;

use crate::{auth, handlers, middleware::auth::require_auth, models::Gateway};

pub fn router(
    pool: PgPool,
    email_sender: Arc<dyn auth::EmailSender>,
    access_secret: String,
    hash_pepper: String,
    master_key: MasterKey,
) -> Router {
    let state = AppState {
        pool,
        email_sender,
        access_secret,
        hash_pepper,
        master_key,
        gateway: Gateway::new(),
    };

    let public = Router::new()
        .route("/auth/request-code", post(auth::request_code))
        .route("/auth/verify-code", post(auth::verify_code))
        .route("/auth/refresh", post(auth::refresh))
        .with_state(state.clone());

    let api = Router::new()
        .route(
            "/groups",
            get(handlers::list_groups).post(handlers::create_group),
        )
        .route("/groups/{id}", get(handlers::get_group))
        .route(
            "/agents",
            get(handlers::list_agents).post(handlers::create_agent),
        )
        .route("/agents/{id}", get(handlers::get_agent))
        .route("/agents/{id}/runs", post(handlers::create_run))
        .route("/runs", get(handlers::list_runs))
        .route("/runs/{id}", get(handlers::get_run))
        .route(
            "/secrets",
            get(handlers::list_secrets).post(handlers::create_secret),
        )
        .route(
            "/secrets/{name}",
            axum::routing::delete(handlers::delete_secret),
        )
        .route("/model/call", post(handlers::call_model))
        .route("/providers", get(handlers::list_providers))
        .layer(middleware::from_fn_with_state(state.clone(), require_auth))
        .with_state(state);

    Router::new()
        .route("/health", get(handlers::health))
        .merge(public)
        .nest("/api/v1", api)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
}

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub email_sender: Arc<dyn auth::EmailSender>,
    pub access_secret: String,
    pub hash_pepper: String,
    pub master_key: MasterKey,
    pub gateway: Gateway,
}
