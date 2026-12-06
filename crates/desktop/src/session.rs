//! Session locale persistée sur disque (`~/.factory/session.json`). Le token
//! ne quitte jamais la machine du client.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use shared::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub email: String,
    pub access_token: String,
    pub refresh_token: String,
    pub account_id: Uuid,
    pub workspace_id: Uuid,
}

fn session_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".factory").join("session.json")
}

pub fn load() -> Option<Session> {
    let content = std::fs::read_to_string(session_path()).ok()?;
    match serde_json::from_str(&content) {
        Ok(session) => Some(session),
        Err(e) => {
            tracing::warn!(error = %e, "session illisible, reconnexion nécessaire");
            None
        }
    }
}

pub fn save(session: &Session) -> AppResult<()> {
    let path = session_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(session)
        .map_err(|e| AppError::Internal(format!("sérialisation de la session: {e}")))?;
    std::fs::write(path, json)?;
    Ok(())
}

pub fn clear() {
    let _ = std::fs::remove_file(session_path());
}
