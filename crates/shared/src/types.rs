//! Shared business types (workspace, channel, agent, workflow, etc.)
//! Each row carries `tenant_id` (= `workspaces.id`) (`SaaS` multi-tenant model).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use crate::transcript::Transcript;

/// Account identifier (table `accounts`, core schema).
pub type AccountId = Uuid;

/// Workspace identifier. The `tenant_id` of business rows points here.
pub type TenantId = Uuid;

/// Channel identifier (categories are channels with `kind = 'category'`).
pub type ChannelId = Uuid;

/// Agent identifier.
pub type AgentId = Uuid;

/// Workflow identifier.
pub type WorkflowId = Uuid;

/// Step identifier.
pub type StepId = Uuid;

/// Session identifier (table `agent_sessions`).
pub type SessionId = Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct Workspace {
    #[schema(value_type = uuid::Uuid)]
    pub id: TenantId,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateWorkspace {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct Agent {
    #[schema(value_type = uuid::Uuid)]
    pub id: AgentId,
    #[schema(value_type = uuid::Uuid)]
    pub tenant_id: TenantId,
    pub name: String,
    pub mission: String,
    /// Default model of the agent (cascade: workspace → channel → agent → workflow → step).
    pub model: Option<String>,
    /// Fallback model in case of outage.
    pub fallback_model: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateAgent {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    #[validate(length(max = 5000))]
    pub mission: String,
    pub model: Option<String>,
    pub fallback_model: Option<String>,
}

/// Mutable state of an agent: a `PATCH` replaces all of it, so a client always
/// sends the whole form. An empty or missing model means "the provider default".
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct UpdateAgent {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    #[validate(length(max = 5000))]
    pub mission: String,
    pub model: Option<String>,
    pub fallback_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

/// Request for a login OTP code (email login, passwordless).
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct RequestCode {
    #[validate(email)]
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RequestCodeResponse {
    pub ok: bool,
}

/// OTP code verification: issues the token pair and creates account / workspace / device as needed.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct VerifyCode {
    #[validate(email)]
    pub email: String,
    #[validate(length(equal = 6))]
    pub code: String,
    /// Required when the account is created (signup), ignored afterwards.
    #[validate(length(min = 3, max = 30))]
    pub unique_username: Option<String>,
    pub platform: String,
    pub public_key: String,
    pub push_token: Option<String>,
}

/// OTP verification result: either the session tokens (existing account), or a
/// request to pick a `unique_username` first (first login = signup). The OTP code
/// is only consumed once the account exists, so the signup step can re-verify.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum VerifyCodeResponse {
    Authenticated {
        access_token: String,
        refresh_token: String,
        #[schema(value_type = uuid::Uuid)]
        account_id: AccountId,
        #[schema(value_type = uuid::Uuid)]
        workspace_id: TenantId,
    },
    SignupRequired,
}

/// Account of the current session, as its owner sees it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AccountProfile {
    #[schema(value_type = uuid::Uuid)]
    pub id: AccountId,
    pub email: String,
    pub name: String,
    pub unique_username: String,
}

/// A human of the workspace, as a mention resolves her: the id the composer
/// writes, and the names the interface shows. No email: a member list is not a
/// directory.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Member {
    #[schema(value_type = uuid::Uuid)]
    pub id: AccountId,
    pub name: String,
    pub unique_username: String,
}

/// Live availability of a `unique_username` handle, for the signup form badge.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UsernameAvailability {
    pub valid: bool,
    pub available: bool,
}

/// Exchanges a refresh token (valid 30 days, stored hashed server-side) for a new
/// JWT access token (15 min). Lets the client restore its session at startup
/// without requesting a new OTP code.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct RefreshRequest {
    #[validate(length(min = 1, max = 200))]
    pub refresh_token: String,
}

/// New token pair: the presented refresh token is revoked, so a replayed one is
/// refused and the client must replace the copy it holds.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RefreshResponse {
    pub access_token: String,
    pub refresh_token: String,
}

/// Secret write (workspace level). `provider` is the id of a provider from the
/// catalog (GET /api/v1/providers) chosen at registration: the key is named by its
/// use, the provider is carried by the row. The plaintext value is never logged
/// nor returned afterwards.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateSecret {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    #[validate(length(min = 1, max = 16_384))]
    pub value: String,
    #[validate(length(min = 1, max = 100))]
    pub provider: String,
}

/// Metadata of a stored secret (table `secrets`). The ciphertext never leaves.
/// The client references a secret by its `id`, never by its name (mere label).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SecretMeta {
    #[schema(value_type = uuid::Uuid)]
    pub id: Uuid,
    pub name: String,
    pub provider: String,
    pub key_version: i32,
    pub updated_at: DateTime<Utc>,
}

/// Provider built into the app, exposed by GET /api/v1/providers. No pricing here:
/// prices change, check them on the provider's official page.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub capabilities: Vec<String>,
    pub models: Vec<String>,
}

/// Status of a session. `running` does not survive an API restart (it becomes
/// `failed(interrupted)`); `waiting_user` does, because its pending call is in the
/// transcript. A session with nothing in flight is `done` or `cancelled`, there is
/// no "inactive" status, and a session is never queued: what waits for its turn is
/// an input, in `pending_inputs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum SessionStatus {
    Running,
    WaitingUser,
    Done,
    Failed,
    Cancelled,
}

/// Row of the `agent_sessions` table: the provider conversation of one agent in
/// one thread, with the queue of what it was told but has not integrated yet.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Session {
    #[schema(value_type = uuid::Uuid)]
    pub id: SessionId,
    #[schema(value_type = uuid::Uuid)]
    pub tenant_id: TenantId,
    /// The channel the session answers in, `None` only for an automatic wake
    /// that has not found its destination yet.
    #[schema(value_type = Option<uuid::Uuid>)]
    pub channel_id: Option<ChannelId>,
    /// The thread it publishes in: `None` only for an automatic wake.
    #[schema(value_type = Option<uuid::Uuid>)]
    pub thread_root_id: Option<Uuid>,
    #[schema(value_type = uuid::Uuid)]
    pub agent_id: AgentId,
    /// Sub-agent session, `None` otherwise. Depth is one.
    #[schema(value_type = Option<uuid::Uuid>)]
    pub parent_session_id: Option<SessionId>,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub trace_id: Option<Uuid>,
    pub kind: String,
    pub status: SessionStatus,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    /// What the session was told and has not integrated yet, FIFO.
    pub pending_inputs: Transcript,
    /// What the provider read, append-only.
    pub transcript: Transcript,
    /// The instructions the session was born with, assembled once before its
    /// first execution and never rewritten. `None` only for a row created before
    /// the column existed, which the engine fills in before its next execution.
    pub system_prompt: Option<String>,
    pub last_activity_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
}

/// A note written straight into a session, queued like a mention in its thread.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateSessionInput {
    #[validate(length(min = 1, max = 8_000))]
    pub text: String,
}

/// Row of the `channels` table: a category, a channel or a direct conversation.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Channel {
    #[schema(value_type = uuid::Uuid)]
    pub id: ChannelId,
    #[schema(value_type = uuid::Uuid)]
    pub tenant_id: TenantId,
    pub kind: String,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub parent_id: Option<ChannelId>,
    pub name: Option<String>,
    pub is_private: bool,
    pub created_at: DateTime<Utc>,
}

/// Channel creation: `kind = category` needs no parent, `channel` may sit under
/// a category or be an orphan (`parent_id = None`), `direct` needs a name.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateChannel {
    #[validate(length(min = 1, max = 20))]
    pub kind: String,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub parent_id: Option<ChannelId>,
    #[validate(length(max = 100))]
    pub name: Option<String>,
    pub is_private: Option<bool>,
}

impl CreateChannel {
    /// Shape rule of the `channels` table, checked before the insert.
    ///
    /// # Errors
    ///
    /// Returns the English `detail` of the 422 when the kind is unknown, when a
    /// category carries a parent, or when a direct channel has no name.
    pub fn validate_shape(&self) -> Result<(), &'static str> {
        if !matches!(self.kind.as_str(), "category" | "channel" | "direct") {
            return Err("kind must be category, channel or direct");
        }
        if self.kind == "category" && self.parent_id.is_some() {
            return Err("a category has no parent");
        }
        if self.kind == "direct" && self.name.is_none() {
            return Err("a direct channel needs a name");
        }
        Ok(())
    }
}

/// Rename: only the display name changes, the kind and the parent stay.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct RenameChannel {
    #[validate(length(min = 1, max = 100))]
    pub name: String,
}

/// Row of the `messages` table.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Message {
    #[schema(value_type = uuid::Uuid)]
    pub id: Uuid,
    #[schema(value_type = uuid::Uuid)]
    pub tenant_id: TenantId,
    #[schema(value_type = uuid::Uuid)]
    pub channel_id: ChannelId,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub thread_root_id: Option<Uuid>,
    /// Producing session, `None` = human author.
    #[schema(value_type = Option<uuid::Uuid>)]
    pub session_id: Option<SessionId>,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub actor_account_id: Option<AccountId>,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub actor_agent_id: Option<AgentId>,
    pub kind: String,
    pub body: String,
    /// What the kind carries besides the text: a question carries the answer it
    /// received. Never required to read the message, always safe to ignore.
    pub payload: serde_json::Value,
    pub external_origin: bool,
    pub created_at: DateTime<Utc>,
}

/// Post a message in a channel. Mentions (`<@agent_id>`) are extracted server-side.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateMessage {
    #[validate(length(min = 1, max = 8_000))]
    pub body: String,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub thread_root_id: Option<Uuid>,
}

/// What a channel shows: a root message and the number of replies in its
/// thread. The replies themselves live in [`ThreadDetail`], they never reach
/// the channel list.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ThreadRoot {
    pub message: Message,
    pub reply_count: i64,
}

/// One thread: its root message and the flat list of its replies (threads are
/// flat, a reply is never a root).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ThreadDetail {
    pub thread: ThreadRoot,
    pub replies: Vec<Message>,
}

/// Row of the `events` table: the workspace log, one row per business fact
/// (model call, run, message, secret). `data` is free-form, scoped to the
/// category, and never holds a prompt, a response or a secret.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Event {
    #[schema(value_type = uuid::Uuid)]
    pub id: Uuid,
    #[schema(value_type = uuid::Uuid)]
    pub tenant_id: TenantId,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub channel_id: Option<ChannelId>,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub trace_id: Option<Uuid>,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub session_id: Option<SessionId>,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub actor_account_id: Option<AccountId>,
    #[schema(value_type = Option<uuid::Uuid>)]
    pub actor_agent_id: Option<AgentId>,
    pub category: String,
    /// Type inside the category: `call`, `started`, `message`, …
    #[serde(rename = "type")]
    pub event_type: String,
    pub data: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

/// WebSocket event pushed to channel subscribers.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsEvent {
    MessageCreated {
        #[schema(value_type = uuid::Uuid)]
        channel_id: ChannelId,
        message: Message,
    },
    /// A message changed after its creation: a question that received its answer.
    /// The whole row comes again, so a client replaces it without reading anything else.
    MessageUpdated {
        #[schema(value_type = uuid::Uuid)]
        channel_id: ChannelId,
        message: Message,
    },
    SessionUpdated {
        #[schema(value_type = uuid::Uuid)]
        channel_id: ChannelId,
        session: Session,
    },
    /// Text an agent is writing right now. Ephemeral: the finished answer only
    /// ever reaches the client as a `MessageCreated` on the same channel.
    SessionDelta {
        #[schema(value_type = uuid::Uuid)]
        channel_id: ChannelId,
        #[schema(value_type = uuid::Uuid)]
        session_id: SessionId,
        #[schema(value_type = uuid::Uuid)]
        agent_id: AgentId,
        delta: String,
    },
}

/// WebSocket client -> server frame.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsCommand {
    Subscribe {
        #[schema(value_type = uuid::Uuid)]
        channel_id: ChannelId,
    },
    Unsubscribe {
        #[schema(value_type = uuid::Uuid)]
        channel_id: ChannelId,
    },
}

#[cfg(test)]
mod tests {
    use super::UpdateAgent;
    use validator::Validate;

    fn agent(name: &str) -> UpdateAgent {
        UpdateAgent {
            name: name.to_string(),
            mission: String::new(),
            model: None,
            fallback_model: None,
        }
    }

    #[test]
    fn update_agent_requires_a_name() {
        assert!(agent("").validate().is_err());
        assert!(agent("bot").validate().is_ok());
    }

    #[test]
    fn update_agent_reads_a_null_model_as_no_model() {
        let parsed: UpdateAgent =
            serde_json::from_str(r#"{"name":"bot","mission":"watch","model":null}"#)
                .expect("payload");
        assert!(parsed.model.is_none());
        assert!(parsed.fallback_model.is_none());
        assert_eq!(parsed.mission, "watch");
    }

    #[test]
    fn update_agent_rejects_an_over_long_name() {
        assert!(agent(&"x".repeat(201)).validate().is_err());
    }
}
