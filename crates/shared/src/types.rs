//! Types métier partagés (workspace, group, agent, workflow, etc.)
//! Chaque ligne porte `tenant_id` (= `workspaces.id`) et `group_id` (modèle `SaaS` multi-clients).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

/// Identifiant de compte (table `accounts`, schéma core).
pub type AccountId = Uuid;

/// Identifiant de workspace. Le `tenant_id` des lignes métier pointe ici.
pub type TenantId = Uuid;

/// Identifiant de groupe (frontière de partage des données).
pub type GroupId = Uuid;

/// Identifiant d'agent.
pub type AgentId = Uuid;

/// Identifiant de workflow.
pub type WorkflowId = Uuid;

/// Identifiant d'étape (step).
pub type StepId = Uuid;

/// Identifiant d'exécution (run).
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
    /// `shared` (défaut) ou `isolated` : aucun agent d'un autre groupe n'accède à un groupe isolé.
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
    /// Modèle par défaut de l'agent (cascade : global → groupe → agent → workflow → étape).
    pub model: Option<String>,
    /// Modèle de secours en cas de panne.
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

/// Demande d'un code OTP de connexion (login par email, sans mot de passe).
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct RequestCode {
    #[validate(email)]
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestCodeResponse {
    pub ok: bool,
}

/// Vérification du code OTP : émet la paire de tokens et crée compte / workspace / device au besoin.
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

/// Échange d'un refresh token (valide 30 jours, stocké hashé côté serveur) contre
/// un nouvel access token JWT (15 min). Permet au client de restaurer sa session
/// au démarrage sans redemander de code OTP.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct RefreshRequest {
    #[validate(length(min = 1, max = 200))]
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshResponse {
    pub access_token: String,
}

/// Écriture d'un secret (niveau workspace). La valeur en clair n'est jamais
/// journalisée et n'est jamais renvoyée ensuite par l'API.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateSecret {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    #[validate(length(min = 1, max = 16_384))]
    pub value: String,
}

/// Métadonnées d'un secret enregistré (table `secrets`). Le ciphertext ne sort jamais.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretMeta {
    pub name: String,
    pub key_version: i32,
    pub updated_at: DateTime<Utc>,
}

/// Déclenchement manuel d'un run d'agent (jalon 2 : un réveil = un appel modèle).
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateRun {
    #[validate(length(min = 1, max = 8_000))]
    pub input: String,
}

/// Ligne de la table `runs` : état courant d'une exécution (le détail est dans `events`).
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

/// Réponse d'un run lancé : état du run + réponse du modèle + usage journalisé.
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
