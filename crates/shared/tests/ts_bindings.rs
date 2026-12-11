//! Exports the TypeScript bindings consumed by the Electron renderer (`apps/desktop`).
//! Run with `TS_RS_EXPORT_DIR=<dir> cargo test -p shared --test ts_bindings`.
//! Without the env var the test is a no-op, so CI can run it as a plain pass.

use std::fmt::Write as _;

use ts_rs::TS;

use shared::model::*;
use shared::types::*;

#[test]
fn export_ts_bindings() {
    let Ok(dir) = std::env::var("TS_RS_EXPORT_DIR") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();

    Workspace::export_all_to(dir).unwrap();
    CreateWorkspace::export_all_to(dir).unwrap();
    Agent::export_all_to(dir).unwrap();
    CreateAgent::export_all_to(dir).unwrap();
    HealthResponse::export_all_to(dir).unwrap();
    RequestCode::export_all_to(dir).unwrap();
    RequestCodeResponse::export_all_to(dir).unwrap();
    VerifyCode::export_all_to(dir).unwrap();
    VerifyCodeResponse::export_all_to(dir).unwrap();
    UsernameAvailability::export_all_to(dir).unwrap();
    RefreshRequest::export_all_to(dir).unwrap();
    RefreshResponse::export_all_to(dir).unwrap();
    CreateSecret::export_all_to(dir).unwrap();
    SecretMeta::export_all_to(dir).unwrap();
    ProviderInfo::export_all_to(dir).unwrap();
    CreateRun::export_all_to(dir).unwrap();
    Run::export_all_to(dir).unwrap();
    RunResponse::export_all_to(dir).unwrap();
    Channel::export_all_to(dir).unwrap();
    CreateChannel::export_all_to(dir).unwrap();
    Message::export_all_to(dir).unwrap();
    CreateMessage::export_all_to(dir).unwrap();
    WsEvent::export_all_to(dir).unwrap();
    WsCommand::export_all_to(dir).unwrap();
    ModelCallRequest::export_all_to(dir).unwrap();
    ChatMessage::export_all_to(dir).unwrap();
    ChatRequest::export_all_to(dir).unwrap();
    ChatResponse::export_all_to(dir).unwrap();
    shared::error::ErrorCode::export_all_to(dir).unwrap();
    shared::error::ErrorResponse::export_all_to(dir).unwrap();
}
