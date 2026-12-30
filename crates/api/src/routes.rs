//! Axum router definition.
//!
//! The `OpenAPI` document is generated from the `#[utoipa::path]` annotations below and
//! served at `GET /api/v1/openapi.json`. The WebSocket endpoint (`/api/v1/ws`) is not part
//! of it (`OpenAPI` does not model WS); its frame types are exported to TS via ts-rs.

use std::sync::Arc;

use axum::{
    middleware,
    routing::{get, patch, post, put},
    Router,
};
use sqlx::PgPool;
use tokio::sync::mpsc;
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use utoipa::OpenApi as _;

use shared::crypto::MasterKey;

use crate::{
    auth, handlers,
    middleware::auth::require_auth,
    models::Gateway,
    ws::{ws_handler, WsHub},
};

#[derive(utoipa::OpenApi)]
#[openapi(
    info(
        title = "Factory API",
        version = "0.1.0",
        description = "REST API of Factory. Server-pushed events go over the WebSocket at /api/v1/ws (not modeled here). Errors are always {\"error\": {\"code\", \"detail\"}} with a stable machine-readable code."
    ),
    paths(
        handlers::health::health,
        auth::handlers::request_code,
        auth::handlers::verify_code,
        auth::handlers::username_available,
        auth::handlers::refresh,
        auth::handlers::me,
        handlers::workspaces::list_workspaces,
        handlers::members::list_members,
        handlers::tools::list_tools,
        handlers::channels::list_channels,
        handlers::channels::create_channel,
        handlers::channels::delete_channel,
        handlers::channels::rename_channel,
        handlers::channels::list_messages,
        handlers::channels::post_message,
        handlers::agents::list_agents,
        handlers::agents::create_agent,
        handlers::agents::get_agent,
        handlers::agents::update_agent,
        handlers::agents::archive_agent,
        handlers::events::list_events,
        handlers::sessions::list_sessions,
        handlers::sessions::get_session,
        handlers::sessions::post_session_input,
        handlers::sessions::delete_session_input,
        handlers::sessions::post_session_answer,
        handlers::sessions::stop_session,
        handlers::secrets::list_secrets,
        handlers::secrets::create_secret,
        handlers::secrets::delete_secret,
        handlers::settings::list_catalog,
        handlers::settings::list_settings,
        handlers::settings::get_resolved,
        handlers::settings::put_setting,
        handlers::settings::delete_setting,
        handlers::model::call_model,
        handlers::model::list_providers,
        handlers::channels::get_thread,
    ),
    components(schemas(
        shared::types::Workspace,
        shared::types::CreateWorkspace,
        shared::types::Agent,
        shared::types::CreateAgent,
        shared::types::UpdateAgent,
        shared::types::HealthResponse,
        shared::types::RequestCode,
        shared::types::RequestCodeResponse,
        shared::types::VerifyCode,
        shared::types::VerifyCodeResponse,
        shared::types::UsernameAvailability,
        shared::types::RefreshRequest,
        shared::types::RefreshResponse,
        shared::types::CreateSecret,
        shared::types::SecretMeta,
        shared::types::ProviderInfo,
        shared::types::Session,
        shared::types::SessionStatus,
        shared::types::CreateSessionInput,
        shared::types::Event,
        shared::types::Channel,
        shared::types::Member,
        shared::types::CreateChannel,
        shared::types::Message,
        shared::types::CreateMessage,
        shared::types::ThreadRoot,
        shared::types::ThreadDetail,
        shared::types::WsEvent,
        shared::types::WsCommand,
        shared::settings::SettingCatalogEntry,
        shared::settings::SettingEntry,
        shared::settings::ResolvedEntry,
        shared::settings::ResolvedSettings,
        shared::settings::PutSetting,
        shared::settings::SettingLevel,
        shared::settings::ReferenceKind,
        shared::cascade::SettingOrigin,
        shared::cascade::ResolvedModel,
        shared::model::ModelCallRequest,
        shared::model::ChatMessage,
        shared::model::ChatRequest,
        shared::model::ChatResponse,
        shared::tool::ToolSpec,
        shared::tool::ToolFlags,
        shared::tool::RiskFlag,
        shared::tool::ToolLocation,
        shared::error::ErrorResponse,
        shared::error::ErrorBody,
        shared::error::ErrorCode,
    )),
    tags(
        (name = "auth", description = "OTP email login"),
        (name = "workspaces", description = "Workspaces of the account"),
        (name = "members", description = "Humans of the workspace"),
        (name = "channels", description = "Channels and messages"),
        (name = "agents", description = "Agents"),
        (name = "sessions", description = "Agent sessions"),
        (name = "secrets", description = "Provider API keys (encrypted at rest)"),
        (name = "settings", description = "Settings catalogue and cascading settings"),
        (name = "model", description = "Model calls and provider catalog"),
        (name = "tools", description = "The tool registry an agent acts with"),
        (name = "health", description = "Health check")
    )
)]
pub struct ApiDoc;

async fn openapi_json() -> axum::Json<utoipa::openapi::OpenApi> {
    axum::Json(ApiDoc::openapi())
}

pub fn router(
    pool: PgPool,
    email_sender: Arc<dyn auth::EmailSender>,
    access_secret: String,
    hash_pepper: String,
    master_key: MasterKey,
    shadow_queue: Option<crate::queue::Pgmq>,
    lease: crate::sessions::Lease,
) -> Router {
    let (starts_tx, starts_rx) = mpsc::channel(64);
    let state = AppState {
        pool,
        email_sender,
        access_secret,
        hash_pepper,
        master_key,
        gateway: Gateway::new(),
        ws_hub: WsHub::default(),
        stops: crate::sessions::Stops::default(),
        in_process: crate::queue::InProcess::new(starts_tx),
        shadow_queue,
        lease,
    };

    tokio::spawn(crate::sessions::dispatch_starts(state.clone(), starts_rx));

    let public = Router::new()
        .route("/auth/request-code", post(auth::request_code))
        .route("/auth/verify-code", post(auth::verify_code))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/username-available", get(auth::username_available))
        .route("/openapi.json", get(openapi_json))
        .with_state(state.clone());

    let api_open = Router::new()
        .route("/ws", get(ws_handler))
        .with_state(state.clone());

    let api = Router::new()
        .route("/auth/me", get(auth::me))
        .route("/workspaces", get(handlers::list_workspaces))
        .route("/members", get(handlers::list_members))
        .route("/tools", get(handlers::list_tools))
        .route(
            "/channels",
            get(handlers::list_channels).post(handlers::create_channel),
        )
        .route(
            "/channels/{id}",
            patch(handlers::rename_channel).delete(handlers::delete_channel),
        )
        .route(
            "/channels/{id}/messages",
            get(handlers::list_messages).post(handlers::post_message),
        )
        .route("/threads/{id}", get(handlers::get_thread))
        .route(
            "/agents",
            get(handlers::list_agents).post(handlers::create_agent),
        )
        .route(
            "/agents/{id}",
            get(handlers::get_agent)
                .patch(handlers::update_agent)
                .delete(handlers::archive_agent),
        )
        .route("/events", get(handlers::list_events))
        .route("/sessions", get(handlers::list_sessions))
        .route("/sessions/{id}", get(handlers::get_session))
        .route("/sessions/{id}/inputs", post(handlers::post_session_input))
        .route(
            "/sessions/{id}/inputs/{input_id}",
            axum::routing::delete(handlers::delete_session_input),
        )
        .route(
            "/sessions/{id}/answers",
            post(handlers::post_session_answer),
        )
        .route("/sessions/{id}/stop", post(handlers::stop_session))
        .route(
            "/secrets",
            get(handlers::list_secrets).post(handlers::create_secret),
        )
        .route(
            "/secrets/{name}",
            axum::routing::delete(handlers::delete_secret),
        )
        .route("/settings/catalog", get(handlers::list_catalog))
        .route("/settings/resolved", get(handlers::get_resolved))
        .route("/settings", get(handlers::list_settings))
        .route(
            "/settings/{key}",
            put(handlers::put_setting).delete(handlers::delete_setting),
        )
        .route("/model/call", post(handlers::call_model))
        .route("/providers", get(handlers::list_providers))
        .layer(middleware::from_fn_with_state(state.clone(), require_auth))
        .with_state(state);

    Router::new()
        .nest(
            "/api/v1",
            Router::new()
                .route("/health", get(handlers::health))
                .merge(public)
                .merge(api)
                .merge(api_open),
        )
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
    pub ws_hub: WsHub,
    pub stops: crate::sessions::Stops,
    /// The in-process wake queue, drained by the dispatcher task: a running
    /// execution never starts a session directly (spawn cycle, see wake.rs).
    pub in_process: crate::queue::InProcess,
    /// The durable queue every wake is also enqueued to when shadow mode is on
    /// (`FACTORY_QUEUE_SHADOW`); best-effort, and nothing dequeues it yet
    /// (roadmap step 2 of docs/architecture-execution.md).
    pub shadow_queue: Option<crate::queue::Pgmq>,
    /// The execution lease of this process: the worker instance id generated at
    /// boot and the tunable TTL / heartbeat (roadmap step 3, decision D5).
    pub lease: crate::sessions::Lease,
}

#[cfg(test)]
mod tests {
    use super::ApiDoc;
    use utoipa::OpenApi;

    const EXPECTED_PATHS: &[&str] = &[
        "/api/v1/health",
        "/api/v1/auth/request-code",
        "/api/v1/auth/verify-code",
        "/api/v1/auth/refresh",
        "/api/v1/auth/me",
        "/api/v1/auth/username-available",
        "/api/v1/workspaces",
        "/api/v1/members",
        "/api/v1/tools",
        "/api/v1/channels",
        "/api/v1/channels/{id}",
        "/api/v1/channels/{id}/messages",
        "/api/v1/threads/{id}",
        "/api/v1/agents",
        "/api/v1/agents/{id}",
        "/api/v1/sessions",
        "/api/v1/sessions/{id}",
        "/api/v1/sessions/{id}/inputs",
        "/api/v1/sessions/{id}/inputs/{input_id}",
        "/api/v1/sessions/{id}/answers",
        "/api/v1/sessions/{id}/stop",
        "/api/v1/secrets",
        "/api/v1/secrets/{id}",
        "/api/v1/settings/catalog",
        "/api/v1/settings/resolved",
        "/api/v1/settings",
        "/api/v1/settings/{key}",
        "/api/v1/model/call",
        "/api/v1/providers",
    ];

    #[test]
    fn openapi_covers_all_rest_routes() {
        let doc = ApiDoc::openapi();
        for expected in EXPECTED_PATHS {
            assert!(
                doc.paths.paths.contains_key(*expected),
                "route {expected} missing from the OpenAPI document"
            );
        }
    }

    #[test]
    fn dump_openapi_schema() {
        let Ok(out) = std::env::var("OPENAPI_OUT") else {
            return;
        };
        let path = std::path::Path::new(&out);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let json = serde_json::to_string_pretty(&ApiDoc::openapi()).unwrap();
        std::fs::write(path, json).unwrap();
    }
}
