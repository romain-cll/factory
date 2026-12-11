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

    let codes = [
        shared::error::codes::DATABASE,
        shared::error::codes::CONFIG,
        shared::error::codes::VALIDATION,
        shared::error::codes::NOT_FOUND,
        shared::error::codes::UNAUTHORIZED,
        shared::error::codes::FORBIDDEN,
        shared::error::codes::CRYPTO,
        shared::error::codes::INTERNAL,
        shared::error::codes::IO,
        shared::error::codes::HTTP,
        shared::error::codes::AUTH_MISSING_HEADER,
        shared::error::codes::AUTH_BAD_FORMAT,
        shared::error::codes::AUTH_TOKEN_INVALID,
        shared::error::codes::AUTH_NO_WORKSPACE,
        shared::error::codes::AUTH_USERNAME_INVALID,
        shared::error::codes::AUTH_USERNAME_TAKEN,
        shared::error::codes::REFRESH_INVALID,
        shared::error::codes::OTP_TOO_MANY_ATTEMPTS,
        shared::error::codes::OTP_INVALID,
        shared::error::codes::EMAIL_SEND_FAILED,
        shared::error::codes::SECRET_NOT_FOUND,
        shared::error::codes::SECRET_INVALID,
        shared::error::codes::AGENT_NOT_FOUND,
        shared::error::codes::RUN_NOT_FOUND,
        shared::error::codes::CHANNEL_NOT_FOUND,
        shared::error::codes::PROVIDER_UNKNOWN,
        shared::error::codes::PROVIDER_CALL_FAILED,
    ];
    let mut out = String::from("export const ERROR_CODES = [\n");
    for code in codes {
        let _ = writeln!(out, "    {code:?},");
    }
    out.push_str("] as const;\n\nexport type ErrorCode = (typeof ERROR_CODES)[number];\n");
    std::fs::write(dir.join("error-codes.ts"), out).unwrap();
}
