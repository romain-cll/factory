//! The settings catalogue: the list of possible keys and their format, defined
//! in code. Per the validated design (docs/design-settings-catalogue.md), the
//! catalogue is the **write-time reference** (key exists, value shape valid,
//! level allowed, reference valid) and the **seeding source** at workspace
//! creation — it is never consulted at resolution time (Decision 2: defaults
//! are rows in the `settings` table).
//!
//! Keys are named after the entity that owns the setting (Decision 1):
//! per-level model keys (`agent.model`, `agent.key`, ... — P1: every level
//! using `*.model` also carries `*.key`, a UUID reference to a `secrets` row,
//! never the secret itself), and family keys settable along the whole chain
//! (`limits.*`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use crate::cascade::{ResolvedModel, SettingOrigin};

/// A setting key of the catalogue. The serde rename is the exact wire name,
/// stored in `settings.key` and exported to TS/OpenAPI from the same source
/// (same pattern as `ErrorCode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub enum SettingKey {
    #[serde(rename = "agent.model")]
    AgentModel,
    #[serde(rename = "agent.key")]
    AgentKey,
    #[serde(rename = "agent.model.fallback")]
    AgentModelFallback,
    #[serde(rename = "workflow.model")]
    WorkflowModel,
    #[serde(rename = "workflow.key")]
    WorkflowKey,
    #[serde(rename = "workflow.model.fallback")]
    WorkflowModelFallback,
    #[serde(rename = "step.model")]
    StepModel,
    #[serde(rename = "step.key")]
    StepKey,
    #[serde(rename = "step.model.fallback")]
    StepModelFallback,
    #[serde(rename = "limits.tool_output_chars")]
    LimitsToolOutputChars,
    #[serde(rename = "limits.max_agent_mentions")]
    LimitsMaxAgentMentions,
    #[serde(rename = "limits.monthly_budget")]
    LimitsMonthlyBudget,
}

/// Where a key may be set. Declaration order is the cascade order, from most
/// general to most specific; the derived `Ord` is the resolution order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SettingLevel {
    Workspace,
    Category,
    Channel,
    Agent,
    Workflow,
    Step,
}

/// What a setting value references, if anything. Drives API-side validation
/// beyond the pure shape check (existence + same tenant), which needs the DB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    /// The value is the UUID of a `secrets` row — a reference, never the secret.
    SecretRow,
}

/// A seeded default value, const-constructible so the catalogue stays a const.
#[derive(Debug, Clone, Copy)]
pub enum DefaultValue {
    /// An integer default (e.g. `limits.tool_output_chars` = 20000).
    Integer(i64),
}

impl DefaultValue {
    /// The default as a jsonb value, for seeding and the catalog endpoint.
    #[must_use]
    pub fn to_json(self) -> Value {
        match self {
            Self::Integer(n) => Value::from(n),
        }
    }
}

/// The static definition of one key.
#[derive(Debug, Clone, Copy)]
pub struct SettingSpec {
    /// The key this spec defines.
    pub key: SettingKey,
    /// One line of English, shown by the catalog endpoint and the desktop form.
    pub description: &'static str,
    /// Levels where this key may be written (write-time rule, enforced on PUT).
    pub levels: &'static [SettingLevel],
    /// The value seeded as a workspace-level row at workspace creation
    /// (Decision 2). `None` = no row is seeded; the key can then resolve to
    /// `Unset` and the consumer applies its own fallback. Never read at
    /// resolution time: defaults live in the settings table as rows.
    pub default: Option<DefaultValue>,
    /// Set for reference keys (`*.key`): the API validates that the referenced
    /// row exists and belongs to the same tenant.
    pub references: Option<ReferenceKind>,
}

/// The full chain, from most general to most specific. `limits.*` keys may be
/// written at every level.
pub(crate) const FULL_CHAIN: &[SettingLevel] = &[
    SettingLevel::Workspace,
    SettingLevel::Category,
    SettingLevel::Channel,
    SettingLevel::Agent,
    SettingLevel::Workflow,
    SettingLevel::Step,
];

const AGENT_MODEL: SettingSpec = SettingSpec {
    key: SettingKey::AgentModel,
    description: "Model this agent calls, as a model id of the provider carried by agent.key.",
    levels: &[SettingLevel::Agent],
    default: None,
    references: None,
};

const AGENT_KEY: SettingSpec = SettingSpec {
    key: SettingKey::AgentKey,
    description: "Reference (UUID) of the secrets row holding the provider API key this agent calls with. The secret itself never enters settings.",
    levels: &[SettingLevel::Agent],
    default: None,
    references: Some(ReferenceKind::SecretRow),
};

const AGENT_MODEL_FALLBACK: SettingSpec = SettingSpec {
    key: SettingKey::AgentModelFallback,
    description: "Fallback model id of the same provider, used when agent.model fails.",
    levels: &[SettingLevel::Agent],
    default: None,
    references: None,
};

const WORKFLOW_MODEL: SettingSpec = SettingSpec {
    key: SettingKey::WorkflowModel,
    description: "Model a workflow's executions call, overriding the executing agent's. Joins with the workflows block.",
    levels: &[SettingLevel::Workflow],
    default: None,
    references: None,
};

const WORKFLOW_KEY: SettingSpec = SettingSpec {
    key: SettingKey::WorkflowKey,
    description: "Reference (UUID) of the secrets row a workflow's executions call with. Joins with the workflows block.",
    levels: &[SettingLevel::Workflow],
    default: None,
    references: Some(ReferenceKind::SecretRow),
};

const WORKFLOW_MODEL_FALLBACK: SettingSpec = SettingSpec {
    key: SettingKey::WorkflowModelFallback,
    description:
        "Fallback model id for workflow.model, same provider. Joins with the workflows block.",
    levels: &[SettingLevel::Workflow],
    default: None,
    references: None,
};

const STEP_MODEL: SettingSpec = SettingSpec {
    key: SettingKey::StepModel,
    description: "Model one step of a workflow calls, the most specific model setting. Joins with the workflows block.",
    levels: &[SettingLevel::Step],
    default: None,
    references: None,
};

const STEP_KEY: SettingSpec = SettingSpec {
    key: SettingKey::StepKey,
    description: "Reference (UUID) of the secrets row a workflow step calls with. Joins with the workflows block.",
    levels: &[SettingLevel::Step],
    default: None,
    references: Some(ReferenceKind::SecretRow),
};

const STEP_MODEL_FALLBACK: SettingSpec = SettingSpec {
    key: SettingKey::StepModelFallback,
    description: "Fallback model id for step.model, same provider. Joins with the workflows block.",
    levels: &[SettingLevel::Step],
    default: None,
    references: None,
};

const LIMITS_TOOL_OUTPUT_CHARS: SettingSpec = SettingSpec {
    key: SettingKey::LimitsToolOutputChars,
    description: "How much of its own output a tool may return, in characters, cut in the middle so the head and the tail both survive. One cap for every tool.",
    levels: FULL_CHAIN,
    default: Some(DefaultValue::Integer(20_000)),
    references: None,
};

const LIMITS_MAX_AGENT_MENTIONS: SettingSpec = SettingSpec {
    key: SettingKey::LimitsMaxAgentMentions,
    description: "How many agents one posted message wakes by mention, the first mentioned in order of appearance; extra mentions stay text, nothing wakes.",
    levels: FULL_CHAIN,
    default: Some(DefaultValue::Integer(3)),
    references: None,
};

const LIMITS_MONTHLY_BUDGET: SettingSpec = SettingSpec {
    key: SettingKey::LimitsMonthlyBudget,
    description: "Monthly spending cap in euros, summed from the events log by the circuit breaker. No default: no row seeded, no cap until set.",
    levels: FULL_CHAIN,
    default: None,
    references: None,
};

/// The whole catalogue, in declaration order.
pub const CATALOG: &[SettingSpec] = &[
    AGENT_MODEL,
    AGENT_KEY,
    AGENT_MODEL_FALLBACK,
    WORKFLOW_MODEL,
    WORKFLOW_KEY,
    WORKFLOW_MODEL_FALLBACK,
    STEP_MODEL,
    STEP_KEY,
    STEP_MODEL_FALLBACK,
    LIMITS_TOOL_OUTPUT_CHARS,
    LIMITS_MAX_AGENT_MENTIONS,
    LIMITS_MONTHLY_BUDGET,
];

impl SettingKey {
    /// Every key of the catalogue, in declaration order.
    pub const ALL: [Self; 12] = [
        Self::AgentModel,
        Self::AgentKey,
        Self::AgentModelFallback,
        Self::WorkflowModel,
        Self::WorkflowKey,
        Self::WorkflowModelFallback,
        Self::StepModel,
        Self::StepKey,
        Self::StepModelFallback,
        Self::LimitsToolOutputChars,
        Self::LimitsMaxAgentMentions,
        Self::LimitsMonthlyBudget,
    ];

    /// Whether this key belongs to the model family — the `*.model`, `*.key`
    /// and `*.model.fallback` keys of the agent/workflow/step levels, which
    /// [`crate::cascade::resolve_model`] reads as one coherent family.
    #[must_use]
    pub const fn is_model_family(self) -> bool {
        matches!(
            self,
            Self::AgentModel
                | Self::AgentKey
                | Self::AgentModelFallback
                | Self::WorkflowModel
                | Self::WorkflowKey
                | Self::WorkflowModelFallback
                | Self::StepModel
                | Self::StepKey
                | Self::StepModelFallback
        )
    }

    /// The exact wire name, stored in `settings.key`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AgentModel => "agent.model",
            Self::AgentKey => "agent.key",
            Self::AgentModelFallback => "agent.model.fallback",
            Self::WorkflowModel => "workflow.model",
            Self::WorkflowKey => "workflow.key",
            Self::WorkflowModelFallback => "workflow.model.fallback",
            Self::StepModel => "step.model",
            Self::StepKey => "step.key",
            Self::StepModelFallback => "step.model.fallback",
            Self::LimitsToolOutputChars => "limits.tool_output_chars",
            Self::LimitsMaxAgentMentions => "limits.max_agent_mentions",
            Self::LimitsMonthlyBudget => "limits.monthly_budget",
        }
    }

    /// Parses a wire name; `None` = unknown key (an orphaned row).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|key| key.as_str() == name).copied()
    }

    /// The spec of this key. Total: every variant has exactly one spec, and the
    /// catalogue lists each variant exactly once (asserted by tests).
    #[must_use]
    pub fn spec(self) -> &'static SettingSpec {
        match self {
            Self::AgentModel => &AGENT_MODEL,
            Self::AgentKey => &AGENT_KEY,
            Self::AgentModelFallback => &AGENT_MODEL_FALLBACK,
            Self::WorkflowModel => &WORKFLOW_MODEL,
            Self::WorkflowKey => &WORKFLOW_KEY,
            Self::WorkflowModelFallback => &WORKFLOW_MODEL_FALLBACK,
            Self::StepModel => &STEP_MODEL,
            Self::StepKey => &STEP_KEY,
            Self::StepModelFallback => &STEP_MODEL_FALLBACK,
            Self::LimitsToolOutputChars => &LIMITS_TOOL_OUTPUT_CHARS,
            Self::LimitsMaxAgentMentions => &LIMITS_MAX_AGENT_MENTIONS,
            Self::LimitsMonthlyBudget => &LIMITS_MONTHLY_BUDGET,
        }
    }

    /// Validates a jsonb value against this key's format (shape only —
    /// reference existence is checked in the API, which has the database).
    ///
    /// # Errors
    /// Returns the clean English `detail` of the 422 when the value does not
    /// match this key's format.
    pub fn validate_value(self, value: &Value) -> Result<(), String> {
        match self {
            Self::AgentModel
            | Self::AgentModelFallback
            | Self::WorkflowModel
            | Self::WorkflowModelFallback
            | Self::StepModel
            | Self::StepModelFallback => validate_model_id(self, value),
            Self::AgentKey | Self::WorkflowKey | Self::StepKey => {
                validate_key_reference(self, value)
            }
            Self::LimitsToolOutputChars => validate_tool_output_chars(value),
            Self::LimitsMaxAgentMentions => validate_max_agent_mentions(value),
            Self::LimitsMonthlyBudget => validate_monthly_budget(value),
        }
    }
}

impl SettingLevel {
    /// The wire name of the level, for error details.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Category => "category",
            Self::Channel => "channel",
            Self::Agent => "agent",
            Self::Workflow => "workflow",
            Self::Step => "step",
        }
    }

    /// The `*.model` key of this level, if the level carries model settings
    /// (Decision 1: only agent, workflow and step do).
    #[must_use]
    pub const fn model_key(self) -> Option<SettingKey> {
        match self {
            Self::Agent => Some(SettingKey::AgentModel),
            Self::Workflow => Some(SettingKey::WorkflowModel),
            Self::Step => Some(SettingKey::StepModel),
            Self::Workspace | Self::Category | Self::Channel => None,
        }
    }

    /// The `*.key` reference key of this level (P1: every level using
    /// `*.model` also carries `*.key` at the same level).
    #[must_use]
    pub const fn key_reference(self) -> Option<SettingKey> {
        match self {
            Self::Agent => Some(SettingKey::AgentKey),
            Self::Workflow => Some(SettingKey::WorkflowKey),
            Self::Step => Some(SettingKey::StepKey),
            Self::Workspace | Self::Category | Self::Channel => None,
        }
    }

    /// The `*.model.fallback` key of this level.
    #[must_use]
    pub const fn model_fallback_key(self) -> Option<SettingKey> {
        match self {
            Self::Agent => Some(SettingKey::AgentModelFallback),
            Self::Workflow => Some(SettingKey::WorkflowModelFallback),
            Self::Step => Some(SettingKey::StepModelFallback),
            Self::Workspace | Self::Category | Self::Channel => None,
        }
    }
}

fn validate_model_id(key: SettingKey, value: &Value) -> Result<(), String> {
    let model = serde_json::from_value::<String>(value.clone())
        .map_err(|_| format!("{} must be a string (a model id)", key.as_str()))?;
    let len = model.chars().count();
    if model.is_empty() || len > 100 {
        return Err(format!("{} must be 1 to 100 characters", key.as_str()));
    }
    Ok(())
}

fn validate_key_reference(key: SettingKey, value: &Value) -> Result<(), String> {
    serde_json::from_value::<Uuid>(value.clone())
        .map(|_| ())
        .map_err(|_| format!("{} must be the UUID of a secrets row", key.as_str()))
}

fn validate_tool_output_chars(value: &Value) -> Result<(), String> {
    let chars = serde_json::from_value::<i64>(value.clone())
        .map_err(|_| "limits.tool_output_chars must be an integer".to_string())?;
    if !(1..=200_000).contains(&chars) {
        return Err("limits.tool_output_chars must be between 1 and 200000".to_string());
    }
    Ok(())
}

fn validate_max_agent_mentions(value: &Value) -> Result<(), String> {
    let cap = serde_json::from_value::<i64>(value.clone())
        .map_err(|_| "limits.max_agent_mentions must be an integer".to_string())?;
    if !(1..=100).contains(&cap) {
        return Err("limits.max_agent_mentions must be between 1 and 100".to_string());
    }
    Ok(())
}

fn validate_monthly_budget(value: &Value) -> Result<(), String> {
    let budget = serde_json::from_value::<f64>(value.clone())
        .map_err(|_| "limits.monthly_budget must be a number".to_string())?;
    if budget < 0.0 {
        return Err("limits.monthly_budget must not be negative".to_string());
    }
    Ok(())
}

/// One row of the `settings` table, as resolution reads it. The API maps
/// database rows to this shape; resolution never sees the database.
#[derive(Debug, Clone)]
pub struct SettingRow {
    /// The wire name of the key (`settings.key`).
    pub key: String,
    /// The stored jsonb value.
    pub value: Value,
    /// Category or channel level; `None` = workspace or agent level and below.
    pub channel_id: Option<Uuid>,
    /// Agent level and below; `None` = workspace or channel level.
    pub agent_id: Option<Uuid>,
    /// Workflow level; `None` = agent level or above.
    pub workflow_id: Option<Uuid>,
    /// Step level; filled only together with `workflow_id`.
    pub step_key: Option<String>,
}

/// One row of `GET /settings`: the stored row plus whether its key is still in
/// the catalogue. Orphaned rows are ignored by resolution but can be deleted.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SettingEntry {
    /// The wire name of the key.
    pub key: String,
    /// The stored jsonb value.
    pub value: Value,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Category or channel level.
    pub channel_id: Option<Uuid>,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Agent level and below.
    pub agent_id: Option<Uuid>,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Workflow level.
    pub workflow_id: Option<Uuid>,
    /// Step level.
    pub step_key: Option<String>,
    /// Last modification (history is in the events log).
    pub updated_at: DateTime<Utc>,
    /// True when the key is no longer in the catalogue: resolution ignores the
    /// row, DELETE still accepts it so a human can clean up.
    pub orphaned: bool,
}

/// One entry of `GET /settings/catalog`: the write-time reference for a key.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SettingCatalogEntry {
    /// The wire name of the key.
    pub key: String,
    /// One line of English, shown by the desktop form.
    pub description: String,
    /// Levels where this key may be written.
    pub levels: Vec<SettingLevel>,
    /// The seeded default, `null` when the key seeds no row (Decision 2).
    pub default: Option<Value>,
    /// Set for reference keys (`*.key`): the value is the UUID of a secrets row.
    pub references: Option<ReferenceKind>,
}

/// One entry of `GET /settings/resolved`: the effective value of a key for a
/// chain, from the rows only (Decision 2).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ResolvedEntry {
    /// The wire name of the key.
    pub key: String,
    /// `None` exactly when `origin` is `Unset`.
    pub value: Option<Value>,
    /// Where the value comes from.
    pub origin: SettingOrigin,
}

/// The response of `GET /settings/resolved`: per-key entries plus the model
/// family resolved as a coherent pair (P1: dynamic inheritance from the
/// executing agent).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ResolvedSettings {
    /// Every catalogue key, resolved individually.
    pub entries: Vec<ResolvedEntry>,
    /// The model family resolved as a coherent model + key pair.
    pub model: ResolvedModel,
}

/// The level target of a setting write or delete: which level columns are
/// filled. All empty = workspace level.
#[derive(Debug, Clone, Default, Deserialize, Validate, ToSchema)]
pub struct SettingTarget {
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Category or channel level.
    pub channel_id: Option<Uuid>,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Agent level and below.
    pub agent_id: Option<Uuid>,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Workflow level; requires `agent_id`.
    pub workflow_id: Option<Uuid>,
    /// Step level; requires `workflow_id`.
    pub step_key: Option<String>,
}

impl SettingTarget {
    /// The shape rule of the level columns, checked before any database call.
    ///
    /// # Errors
    /// Returns the English `detail` of the 422 when `channel_id` and `agent_id`
    /// are both set, when `workflow_id` has no `agent_id`, or when `step_key`
    /// has no `workflow_id`.
    pub fn validate_shape(&self) -> Result<(), &'static str> {
        if self.channel_id.is_some() && self.agent_id.is_some() {
            return Err("a row targets either a channel or an agent, never both");
        }
        if self.workflow_id.is_some() && self.agent_id.is_none() {
            return Err("workflow_id requires agent_id");
        }
        if self.step_key.is_some() && self.workflow_id.is_none() {
            return Err("step_key requires workflow_id");
        }
        Ok(())
    }

    /// The level this target writes at. Category and channel share
    /// `channel_id`; resolution disambiguates them with the chain.
    #[must_use]
    pub fn level(&self) -> SettingLevel {
        if self.step_key.is_some() {
            return SettingLevel::Step;
        }
        if self.workflow_id.is_some() {
            return SettingLevel::Workflow;
        }
        if self.agent_id.is_some() {
            return SettingLevel::Agent;
        }
        if self.channel_id.is_some() {
            return SettingLevel::Channel;
        }
        SettingLevel::Workspace
    }

    /// Whether this target is the workspace level (no level column filled).
    #[must_use]
    pub fn is_workspace(&self) -> bool {
        self.channel_id.is_none()
            && self.agent_id.is_none()
            && self.workflow_id.is_none()
            && self.step_key.is_none()
    }
}

/// Body of `PUT /settings/{key}`: the value plus the level target.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct PutSetting {
    /// The jsonb value, validated against the key's format.
    pub value: Value,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Category or channel level.
    pub channel_id: Option<Uuid>,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Agent level and below.
    pub agent_id: Option<Uuid>,
    #[schema(value_type = Option<uuid::Uuid>)]
    /// Workflow level; requires `agent_id`.
    pub workflow_id: Option<Uuid>,
    /// Step level; requires `workflow_id`.
    pub step_key: Option<String>,
}

impl PutSetting {
    /// The level target of this write.
    #[must_use]
    pub fn target(&self) -> SettingTarget {
        SettingTarget {
            channel_id: self.channel_id,
            agent_id: self.agent_id,
            workflow_id: self.workflow_id,
            step_key: self.step_key.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_has_exactly_one_spec_and_catalog_entry() {
        assert_eq!(SettingKey::ALL.len(), CATALOG.len());
        for (index, key) in SettingKey::ALL.iter().enumerate() {
            assert_eq!(CATALOG[index].key, *key, "catalog order matches ALL");
            assert_eq!(key.spec().key, *key, "spec matches the variant");
        }
    }

    #[test]
    fn wire_names_are_unique_and_roundtrip() {
        let mut names: Vec<&str> = SettingKey::ALL.iter().map(|k| k.as_str()).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "two keys share a wire name");
        for key in SettingKey::ALL {
            assert_eq!(SettingKey::from_name(key.as_str()), Some(key));
        }
        assert_eq!(SettingKey::from_name("models.default"), None);
        assert_eq!(SettingKey::from_name(""), None);
    }

    #[test]
    fn every_spec_has_description_levels_and_consistent_reference() {
        for spec in CATALOG {
            assert!(
                !spec.description.is_empty(),
                "{} has no description",
                spec.key.as_str()
            );
            assert!(
                !spec.levels.is_empty(),
                "{} has no level",
                spec.key.as_str()
            );
            let expects_reference = matches!(
                spec.key,
                SettingKey::AgentKey | SettingKey::WorkflowKey | SettingKey::StepKey
            );
            assert_eq!(
                spec.references == Some(ReferenceKind::SecretRow),
                expects_reference,
                "{} reference flag",
                spec.key.as_str()
            );
        }
    }

    #[test]
    fn model_keys_are_agent_workflow_step_only() {
        for key in SettingKey::ALL {
            let spec = key.spec();
            let is_model_family = spec.levels.len() == 1
                && matches!(
                    spec.levels[0],
                    SettingLevel::Agent | SettingLevel::Workflow | SettingLevel::Step
                );
            if is_model_family {
                assert!(
                    !spec.levels.contains(&SettingLevel::Workspace)
                        && !spec.levels.contains(&SettingLevel::Category)
                        && !spec.levels.contains(&SettingLevel::Channel),
                    "{} must not be settable at workspace/category/channel",
                    key.as_str()
                );
            }
        }
        assert_eq!(SettingKey::AgentModel.spec().levels, &[SettingLevel::Agent]);
        assert_eq!(
            SettingKey::WorkflowModel.spec().levels,
            &[SettingLevel::Workflow]
        );
        assert_eq!(SettingKey::StepModel.spec().levels, &[SettingLevel::Step]);
    }

    #[test]
    fn limits_keys_cover_the_full_chain() {
        for key in [
            SettingKey::LimitsToolOutputChars,
            SettingKey::LimitsMaxAgentMentions,
            SettingKey::LimitsMonthlyBudget,
        ] {
            assert_eq!(key.spec().levels, FULL_CHAIN, "{} levels", key.as_str());
        }
    }

    #[test]
    fn defaulted_keys_seed_their_catalogue_default() {
        for spec in CATALOG {
            let expected = match spec.key {
                SettingKey::LimitsToolOutputChars => Some(Value::from(20_000)),
                SettingKey::LimitsMaxAgentMentions => Some(Value::from(3)),
                _ => None,
            };
            assert_eq!(
                spec.default.map(DefaultValue::to_json),
                expected,
                "{} default",
                spec.key.as_str()
            );
        }
    }

    #[test]
    fn every_declared_default_validates_against_its_own_schema() {
        for spec in CATALOG {
            if let Some(default) = spec.default {
                spec.key
                    .validate_value(&default.to_json())
                    .unwrap_or_else(|e| panic!("{} default rejected: {e}", spec.key.as_str()));
            }
        }
    }

    #[test]
    fn level_helpers_map_model_keys_per_level() {
        assert_eq!(
            SettingLevel::Agent.model_key(),
            Some(SettingKey::AgentModel)
        );
        assert_eq!(
            SettingLevel::Agent.key_reference(),
            Some(SettingKey::AgentKey)
        );
        assert_eq!(
            SettingLevel::Agent.model_fallback_key(),
            Some(SettingKey::AgentModelFallback)
        );
        assert_eq!(
            SettingLevel::Workflow.model_key(),
            Some(SettingKey::WorkflowModel)
        );
        assert_eq!(
            SettingLevel::Step.key_reference(),
            Some(SettingKey::StepKey)
        );
        assert_eq!(SettingLevel::Workspace.model_key(), None);
        assert_eq!(SettingLevel::Category.key_reference(), None);
        assert_eq!(SettingLevel::Channel.model_fallback_key(), None);
    }

    #[test]
    fn validate_value_accepts_and_rejects_boundaries() {
        let model = SettingKey::AgentModel;
        assert!(model.validate_value(&Value::from("mistral-large")).is_ok());
        assert!(model.validate_value(&Value::from("")).is_err());
        assert!(model.validate_value(&Value::from("x".repeat(101))).is_err());
        assert!(model.validate_value(&Value::from(42)).is_err());
        assert!(model.validate_value(&Value::Null).is_err());

        let key = SettingKey::AgentKey;
        let id = Uuid::new_v4();
        assert!(key.validate_value(&Value::from(id.to_string())).is_ok());
        assert!(key.validate_value(&Value::from("not-a-uuid")).is_err());
        assert!(key.validate_value(&Value::from(42)).is_err());

        let cap = SettingKey::LimitsToolOutputChars;
        assert!(cap.validate_value(&Value::from(1)).is_ok());
        assert!(cap.validate_value(&Value::from(200_000)).is_ok());
        assert!(cap.validate_value(&Value::from(0)).is_err());
        assert!(cap.validate_value(&Value::from(200_001)).is_err());
        assert!(cap.validate_value(&Value::from(-1)).is_err());
        assert!(cap.validate_value(&Value::from(1.5)).is_err());
        assert!(cap.validate_value(&Value::from("20000")).is_err());

        let mentions = SettingKey::LimitsMaxAgentMentions;
        assert!(mentions.validate_value(&Value::from(1)).is_ok());
        assert!(mentions.validate_value(&Value::from(3)).is_ok());
        assert!(mentions.validate_value(&Value::from(100)).is_ok());
        assert!(mentions.validate_value(&Value::from(0)).is_err());
        assert!(mentions.validate_value(&Value::from(101)).is_err());
        assert!(mentions.validate_value(&Value::from(-1)).is_err());
        assert!(mentions.validate_value(&Value::from(1.5)).is_err());
        assert!(mentions.validate_value(&Value::from("3")).is_err());

        let budget = SettingKey::LimitsMonthlyBudget;
        assert!(budget.validate_value(&Value::from(0)).is_ok());
        assert!(budget.validate_value(&Value::from(19.99)).is_ok());
        assert!(budget.validate_value(&Value::from(-0.01)).is_err());
        assert!(budget.validate_value(&Value::from("10")).is_err());
    }

    #[test]
    fn target_shape_rules() {
        let channel = Uuid::new_v4();
        let agent = Uuid::new_v4();
        let workflow = Uuid::new_v4();
        let both = SettingTarget {
            channel_id: Some(channel),
            agent_id: Some(agent),
            workflow_id: None,
            step_key: None,
        };
        assert!(both.validate_shape().is_err());
        let orphan_workflow = SettingTarget {
            channel_id: None,
            agent_id: None,
            workflow_id: Some(workflow),
            step_key: None,
        };
        assert!(orphan_workflow.validate_shape().is_err());
        let orphan_step = SettingTarget {
            channel_id: None,
            agent_id: Some(agent),
            workflow_id: None,
            step_key: Some("s".to_string()),
        };
        assert!(orphan_step.validate_shape().is_err());
        let workspace = SettingTarget::default();
        assert!(workspace.validate_shape().is_ok());
        assert!(workspace.is_workspace());
        assert_eq!(workspace.level(), SettingLevel::Workspace);
        let step = SettingTarget {
            channel_id: None,
            agent_id: Some(agent),
            workflow_id: Some(workflow),
            step_key: Some("recherche".to_string()),
        };
        assert!(step.validate_shape().is_ok());
        assert!(!step.is_workspace());
        assert_eq!(step.level(), SettingLevel::Step);
    }
}
