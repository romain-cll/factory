//! Shared business types (workspace, group, agent, workflow, etc.)
//! Each row carries `tenant_id` (= `workspaces.id`) and `group_id` (`SaaS` multi-tenant model).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

/// Account identifier (table `accounts`, core schema).
pub type AccountId = Uuid;

/// Workspace identifier. The `tenant_id` of business rows points here.
pub type TenantId = Uuid;

/// Group identifier (data-sharing boundary).
pub type GroupId = Uuid;

/// Agent identifier.
pub type AgentId = Uuid;

/// Workflow identifier.
pub type WorkflowId = Uuid;

/// Step identifier.
pub type StepId = Uuid;

/// Run identifier.
pub type RunId = Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct Workspace {
    pub id: TenantId,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateWorkspace {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct Group {
    pub id: GroupId,
    pub tenant_id: TenantId,
    pub name: String,
    /// `shared` (default) or `isolated`: no agent from another group can access an isolated group.
    pub visibility: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateGroup {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    #[serde(default = "default_shared")]
    pub visibility: String,
}

fn default_shared() -> String {
    "shared".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct Agent {
    pub id: AgentId,
    pub tenant_id: TenantId,
    pub group_id: GroupId,
    pub name: String,
    pub mission: String,
    /// Default model of the agent (cascade: global → group → agent → workflow → step).
    pub model: Option<String>,
    /// Fallback model in case of outage.
    pub fallback_model: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateAgent {
    pub group_id: GroupId,
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    #[validate(length(max = 5000))]
    pub mission: String,
    pub model: Option<String>,
    pub fallback_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

/// Request for a login OTP code (email login, passwordless).
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct RequestCode {
    #[validate(email)]
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestCodeResponse {
    pub ok: bool,
}

/// OTP code verification: issues the token pair and creates account / workspace / device as needed.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct VerifyCode {
    #[validate(email)]
    pub email: String,
    #[validate(length(equal = 6))]
    pub code: String,
    pub platform: String,
    pub public_key: String,
    pub push_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyCodeResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub account_id: AccountId,
    pub workspace_id: TenantId,
}

/// Exchanges a refresh token (valid 30 days, stored hashed server-side) for a new
/// JWT access token (15 min). Lets the client restore its session at startup
/// without requesting a new OTP code.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct RefreshRequest {
    #[validate(length(min = 1, max = 200))]
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshResponse {
    pub access_token: String,
}

/// Secret write (workspace level). `provider` is the id of a provider from the
/// catalog (GET /api/v1/providers) chosen at registration: the key is named by its
/// use, the provider is carried by the row. The plaintext value is never logged
/// nor returned afterwards.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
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
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretMeta {
    pub id: Uuid,
    pub name: String,
    pub provider: String,
    pub key_version: i32,
    pub updated_at: DateTime<Utc>,
}

/// Provider built into the app, exposed by GET /api/v1/providers. No pricing here:
/// prices change, check them on the provider's official page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub capabilities: Vec<String>,
    pub models: Vec<String>,
}

/// Manual trigger of an agent run (milestone 2: one wake-up = one model call).
/// `key` = id of the secret (table `secrets`) carrying the provider and the API key.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateRun {
    pub key: Uuid,
    #[validate(length(min = 1, max = 8_000))]
    pub input: String,
}

/// Row of the `runs` table: current state of an execution (details are in `events`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub id: RunId,
    pub trace_id: Option<Uuid>,
    pub tenant_id: TenantId,
    pub group_id: GroupId,
    pub agent_id: Option<AgentId>,
    pub kind: String,
    pub status: String,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Response of a launched run: run state + model answer + logged usage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResponse {
    pub run: Run,
    pub answer: Option<String>,
    pub model: Option<String>,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
    pub cost_eur: Option<f64>,
    pub latency_ms: Option<u64>,
}
