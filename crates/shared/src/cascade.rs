//! Settings cascade: workspace → channel → agent → workflow → step.
//! The most specific setting (rightmost) wins.
//!
//! Resolution reads **only** the `settings` rows (Decision 2: the catalogue is
//! never consulted at read time — defaults are seeded rows). The model family
//! resolves as a coherent pair per rank (P1): model id and `*.key` reference
//! from the same rank, walking step → workflow → **executing agent** — a
//! runtime parameter, never a static parent (dynamic inheritance).
//!
//! Every rung of the chain is optional (Romain's resolved-endpoint contract):
//! resolution runs over the rungs provided in the query, plus the workspace
//! rung always as last resort. A rung that is not provided matches no row, so
//! a channel-only query resolves `limits.*` over channel → category →
//! workspace and the model family as `Unset` (a channel has no model setting).

use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::settings::{SettingKey, SettingLevel, SettingRow, FULL_CHAIN};

/// Resolves a cascading setting. `levels` is ordered from most general to most
/// specific; returns the first `Some` starting from the right.
#[must_use]
pub fn resolve<T: Clone>(levels: &[Option<T>]) -> Option<T> {
    levels.iter().rev().find_map(Clone::clone)
}

/// The chain a setting resolves against. Every rung is optional: resolution
/// runs over the rungs provided, plus the workspace rung always as last
/// resort. `agent_id` is the EXECUTING agent — a runtime parameter of the
/// execution, not a static parent: workflow and step levels inherit from
/// whoever runs them (P1, Fred/Bob scenario in the tests).
#[derive(Debug, Clone)]
pub struct Chain {
    /// The category of the origin channel, `None` for a direct channel or an
    /// automatic wake without a channel yet.
    pub category_id: Option<Uuid>,
    /// The origin channel, `None` for an automatic wake without a channel yet.
    pub channel_id: Option<Uuid>,
    /// The executing agent, `None` when the query targets a channel or the
    /// workspace only. Agent-level rows match this id; workflow and step
    /// rows are scoped to the workflow and apply to whoever executes it.
    pub agent_id: Option<Uuid>,
    /// The workflow being executed, `None` for a free agent.
    pub workflow_id: Option<Uuid>,
    /// The step being executed within the workflow.
    pub step_key: Option<String>,
}

/// Where the effective value of a key comes from. Values come from rows only
/// (Decision 2: the catalogue is never consulted at resolution time).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SettingOrigin {
    /// A row of the chain, at this level.
    Level(SettingLevel),
    /// No row anywhere in the chain. First-class state, not an error: only
    /// possible for keys that seed no default row (e.g. `agent.model` before
    /// the user sets it). The consumer applies its own fallback (e.g. the
    /// provider default at call time).
    Unset,
}

/// The resolved value of one key for a chain.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ResolvedSetting {
    /// `None` exactly when `origin` is `Unset`.
    pub value: Option<Value>,
    /// Where the value comes from.
    pub origin: SettingOrigin,
}

/// The model family resolved as a coherent pair (P1): model id and `*.key`
/// reference from the same rank, walking step → workflow → executing agent.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ResolvedModel {
    /// The model id, `None` when `origin` is `Unset`.
    pub model: Option<String>,
    /// The UUID of the `secrets` row to call with, `None` when `Unset`.
    #[schema(value_type = Option<uuid::Uuid>)]
    pub key_id: Option<Uuid>,
    /// The fallback model id at the winning rank, when set.
    pub fallback_model: Option<String>,
    /// Where the pair comes from.
    pub origin: SettingOrigin,
}

/// The chain rank a row matches, if any.
///
/// Workflow and step rows are scoped to the workflow (`workflow_id`,
/// `step_key`) and apply to **whoever executes it** — their `agent_id` is the
/// owner metadata the table CHECK requires, not a filter (P1: dynamic
/// inheritance, Fred/Bob scenario). Agent rows match the executing agent.
/// Channel rows match the origin channel before the category (validated
/// Dec 7th rule). A rung absent from the chain matches no row; the workspace
/// rung (no level column filled) always matches, as last resort. Shapes the
/// table CHECKs refuse never match.
fn rank_of(row: &SettingRow, chain: &Chain) -> Option<SettingLevel> {
    match (
        row.channel_id,
        row.agent_id,
        row.workflow_id,
        row.step_key.as_deref(),
    ) {
        (None, None, None, None) => Some(SettingLevel::Workspace),
        (Some(channel_id), None, None, None) => {
            if Some(channel_id) == chain.channel_id {
                Some(SettingLevel::Channel)
            } else if Some(channel_id) == chain.category_id {
                Some(SettingLevel::Category)
            } else {
                None
            }
        }
        (None, Some(agent_id), None, None) => {
            (Some(agent_id) == chain.agent_id).then_some(SettingLevel::Agent)
        }
        (None, Some(_owner), Some(workflow_id), None) => {
            (chain.workflow_id == Some(workflow_id)).then_some(SettingLevel::Workflow)
        }
        (None, Some(_owner), Some(workflow_id), Some(step_key)) => {
            (chain.workflow_id == Some(workflow_id) && chain.step_key.as_deref() == Some(step_key))
                .then_some(SettingLevel::Step)
        }
        _ => None,
    }
}

/// Resolves one key for the chain: among the rows matching the provided rungs
/// (the workspace rung always matches, as last resort), the most specific
/// level wins, restricted to the levels the key may be written at. `Unset`
/// when no row matches. Reads only the rows — never the catalogue
/// (Decision 2).
#[must_use]
pub fn resolve_key(rows: &[SettingRow], chain: &Chain, key: SettingKey) -> ResolvedSetting {
    let spec = key.spec();
    rows.iter()
        .filter(|row| row.key == key.as_str())
        .filter_map(|row| rank_of(row, chain).map(|level| (level, row)))
        .filter(|(level, _)| spec.levels.contains(level))
        .max_by_key(|(level, _)| *level)
        .map_or(
            ResolvedSetting {
                value: None,
                origin: SettingOrigin::Unset,
            },
            |(level, row)| ResolvedSetting {
                value: Some(row.value.clone()),
                origin: SettingOrigin::Level(level),
            },
        )
}

/// Resolves one key as a positive integer for the chain, with a defensive
/// fallback. The value comes from the rows only (Decision 2): a missing row
/// (`Unset`) or a value that no longer passes the key's write-time validation
/// — only reachable in a hand-edited database, every workspace holds a seeded
/// row for a defaulted key — yields `fallback`, the consumer's historical
/// constant. The catalogue is never consulted at read time.
#[must_use]
pub fn resolve_usize(
    rows: &[SettingRow],
    chain: &Chain,
    key: SettingKey,
    fallback: usize,
) -> usize {
    let resolved = resolve_key(rows, chain, key);
    let Some(value) = resolved.value else {
        return fallback;
    };
    if key.validate_value(&value).is_err() {
        return fallback;
    }
    value
        .as_i64()
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(fallback)
}

/// The row of `key` matching `level` in the chain, if any.
fn find_row<'a>(
    rows: &'a [SettingRow],
    chain: &Chain,
    key: SettingKey,
    level: SettingLevel,
) -> Option<&'a SettingRow> {
    rows.iter()
        .find(|row| row.key == key.as_str() && rank_of(row, chain) == Some(level))
}

/// Resolves the model family as a coherent pair (P1): walks the chain from the
/// most specific level, the first level carrying a `*.model` row wins, and the
/// model id, the `*.key` reference and the fallback are read from that **same
/// rank**. Only the agent, workflow and step rungs carry model keys, and only
/// the rungs present in the chain match — a channel-only or empty query
/// resolves the model family as `Unset` (a channel has no model setting; the
/// consumer applies its own fallback). Inheritance is dynamic: workflow and
/// step ranks are scoped to the workflow and apply to whoever executes it; the
/// agent rank matches the executing agent. A model row without its key row at
/// the same rank cannot happen through the API (write-time rule) and
/// defensively resolves `Unset`.
#[must_use]
pub fn resolve_model(rows: &[SettingRow], chain: &Chain) -> ResolvedModel {
    for level in FULL_CHAIN.iter().rev() {
        let Some(model_key) = level.model_key() else {
            continue;
        };
        let Some(model_row) = find_row(rows, chain, model_key, *level) else {
            continue;
        };
        let Some(key_ref) = level.key_reference() else {
            continue;
        };
        let Some(key_row) = find_row(rows, chain, key_ref, *level) else {
            return ResolvedModel {
                model: None,
                key_id: None,
                fallback_model: None,
                origin: SettingOrigin::Unset,
            };
        };
        let fallback = level
            .model_fallback_key()
            .and_then(|fallback_key| find_row(rows, chain, fallback_key, *level));
        return ResolvedModel {
            model: model_row.value.as_str().map(str::to_owned),
            key_id: key_row
                .value
                .as_str()
                .and_then(|raw| Uuid::parse_str(raw).ok()),
            fallback_model: fallback.and_then(|row| row.value.as_str().map(str::to_owned)),
            origin: SettingOrigin::Level(*level),
        };
    }
    ResolvedModel {
        model: None,
        key_id: None,
        fallback_model: None,
        origin: SettingOrigin::Unset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingKey;

    fn row(
        key: &str,
        value: Value,
        channel_id: Option<Uuid>,
        agent_id: Option<Uuid>,
        workflow_id: Option<Uuid>,
        step_key: Option<&str>,
    ) -> SettingRow {
        SettingRow {
            key: key.to_string(),
            value,
            channel_id,
            agent_id,
            workflow_id,
            step_key: step_key.map(str::to_owned),
        }
    }

    fn chain(agent_id: Uuid, workflow_id: Option<Uuid>, step_key: Option<&str>) -> Chain {
        Chain {
            category_id: None,
            channel_id: None,
            agent_id: Some(agent_id),
            workflow_id,
            step_key: step_key.map(str::to_owned),
        }
    }

    #[test]
    fn no_setting_gives_none() {
        let levels: [Option<&str>; 5] = [None, None, None, None, None];
        assert_eq!(resolve(&levels), None);
    }

    #[test]
    fn most_specific_wins() {
        let levels = [
            Some("workspace"),
            Some("channel"),
            Some("agent"),
            None,
            None,
        ];
        assert_eq!(resolve(&levels), Some("agent"));
    }

    #[test]
    fn falls_back_to_upper_level_when_empty() {
        let levels = [Some("workspace"), None, None, None, Some("step")];
        assert_eq!(resolve(&levels), Some("step"));
        let levels2 = [Some("workspace"), None, Some("agent"), None, None];
        assert_eq!(resolve(&levels2), Some("agent"));
    }

    #[test]
    fn workspace_alone_is_enough() {
        let levels = [Some(42), None, None, None, None];
        assert_eq!(resolve(&levels), Some(42));
    }

    /// The agent-level row wins for its agent; another executing agent falls
    /// back to the workspace row.
    #[test]
    fn resolve_key_most_specific_level_wins() {
        let agent = Uuid::new_v4();
        let other = Uuid::new_v4();
        let rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(20_000),
                None,
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(5_000),
                None,
                Some(agent),
                None,
                None,
            ),
        ];
        let resolved = resolve_key(
            &rows,
            &chain(agent, None, None),
            SettingKey::LimitsToolOutputChars,
        );
        assert_eq!(resolved.value, Some(Value::from(5_000)));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Agent));
        let resolved = resolve_key(
            &rows,
            &chain(other, None, None),
            SettingKey::LimitsToolOutputChars,
        );
        assert_eq!(resolved.value, Some(Value::from(20_000)));
        assert_eq!(
            resolved.origin,
            SettingOrigin::Level(SettingLevel::Workspace)
        );
    }

    /// Agent beats channel; without the agent row, the origin channel beats
    /// the category.
    #[test]
    fn resolve_key_channel_beats_category_and_agent_beats_channel() {
        let category = Uuid::new_v4();
        let channel = Uuid::new_v4();
        let agent = Uuid::new_v4();
        let rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(1),
                Some(category),
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(2),
                Some(channel),
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(3),
                None,
                Some(agent),
                None,
                None,
            ),
        ];
        let mut chain = chain(agent, None, None);
        chain.category_id = Some(category);
        chain.channel_id = Some(channel);
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(3)));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Agent));
        let rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(1),
                Some(category),
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(2),
                Some(channel),
                None,
                None,
                None,
            ),
        ];
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(2)));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Channel));
    }

    /// A hand-made agent.model row at workspace rank (impossible via the API)
    /// must not resolve: the key is not allowed at that level.
    #[test]
    fn resolve_key_respects_allowed_levels() {
        let agent = Uuid::new_v4();
        let rows = vec![row("agent.model", Value::from("C"), None, None, None, None)];
        let resolved = resolve_key(&rows, &chain(agent, None, None), SettingKey::AgentModel);
        assert_eq!(resolved.origin, SettingOrigin::Unset);
        assert_eq!(resolved.value, None);
    }

    #[test]
    fn resolve_key_unset_when_no_row_matches() {
        let agent = Uuid::new_v4();
        let resolved = resolve_key(&[], &chain(agent, None, None), SettingKey::AgentModel);
        assert_eq!(resolved.origin, SettingOrigin::Unset);
        assert_eq!(resolved.value, None);
    }

    #[test]
    fn resolve_usize_reads_the_most_specific_row() {
        let agent = Uuid::new_v4();
        let channel = Uuid::new_v4();
        let rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(20_000),
                None,
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(5_000),
                Some(channel),
                None,
                None,
                None,
            ),
        ];
        let mut full = chain(agent, None, None);
        full.channel_id = Some(channel);
        assert_eq!(
            resolve_usize(&rows, &full, SettingKey::LimitsToolOutputChars, 20_000),
            5_000
        );
        let other = chain(agent, None, None);
        assert_eq!(
            resolve_usize(&rows, &other, SettingKey::LimitsToolOutputChars, 20_000),
            20_000,
            "another chain falls back to the workspace row"
        );
    }

    #[test]
    fn resolve_usize_falls_back_when_unset_or_hand_edited() {
        let agent = Uuid::new_v4();
        let only_agent = chain(agent, None, None);
        assert_eq!(
            resolve_usize(&[], &only_agent, SettingKey::LimitsMaxAgentMentions, 3),
            3,
            "no row anywhere: the consumer's fallback"
        );
        for broken in [
            Value::from(0),
            Value::from(101),
            Value::from(-1),
            Value::from("3"),
            Value::Null,
        ] {
            let rows = vec![row(
                "limits.max_agent_mentions",
                broken,
                None,
                None,
                None,
                None,
            )];
            assert_eq!(
                resolve_usize(&rows, &only_agent, SettingKey::LimitsMaxAgentMentions, 3),
                3,
                "a hand-edited value that fails the write-time validation falls back"
            );
        }
        let rows = vec![row(
            "limits.max_agent_mentions",
            Value::from(7),
            None,
            None,
            None,
            None,
        )];
        assert_eq!(
            resolve_usize(&rows, &only_agent, SettingKey::LimitsMaxAgentMentions, 3),
            7
        );
    }

    /// Romain's Fred/Bob scenario (P1): a workspace has key A; agent Fred is
    /// set to model C on key A; a workflow's "recherche" step has the finer
    /// setting model B on key B; the workflow and its other step have no
    /// setting. Fred executes → inherits C / A except the step override B / B.
    /// Bob (model A, key A) executes the same workflow → inherits A / A,
    /// except the "recherche" step which keeps B / B.
    fn fred_bob_rows(
        fred: Uuid,
        bob: Uuid,
        workflow: Uuid,
        key_a: Uuid,
        key_b: Uuid,
    ) -> Vec<SettingRow> {
        vec![
            row(
                "agent.model",
                Value::from("C"),
                None,
                Some(fred),
                None,
                None,
            ),
            row(
                "agent.key",
                Value::from(key_a.to_string()),
                None,
                Some(fred),
                None,
                None,
            ),
            row("agent.model", Value::from("A"), None, Some(bob), None, None),
            row(
                "agent.key",
                Value::from(key_a.to_string()),
                None,
                Some(bob),
                None,
                None,
            ),
            row(
                "step.model",
                Value::from("B"),
                None,
                Some(fred),
                Some(workflow),
                Some("recherche"),
            ),
            row(
                "step.key",
                Value::from(key_b.to_string()),
                None,
                Some(fred),
                Some(workflow),
                Some("recherche"),
            ),
        ]
    }

    /// Bob executes the same workflow: the step override still wins —
    /// inheritance is dynamic, the step row is scoped to the workflow.
    #[test]
    fn fred_bob_step_override_wins_for_any_executing_agent() {
        let fred = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let workflow = Uuid::new_v4();
        let key_a = Uuid::new_v4();
        let key_b = Uuid::new_v4();
        let rows = fred_bob_rows(fred, bob, workflow, key_a, key_b);

        let resolved = resolve_model(&rows, &chain(fred, Some(workflow), Some("recherche")));
        assert_eq!(resolved.model.as_deref(), Some("B"));
        assert_eq!(resolved.key_id, Some(key_b));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Step));

        let resolved = resolve_model(&rows, &chain(bob, Some(workflow), Some("recherche")));
        assert_eq!(resolved.model.as_deref(), Some("B"));
        assert_eq!(resolved.key_id, Some(key_b));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Step));
    }

    /// The workflow rank itself has no workflow.* row, so the executing
    /// agent's pair wins; the other step ("writing") has no override either.
    #[test]
    fn fred_bob_workflow_and_other_step_inherit_from_executing_agent() {
        let fred = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let workflow = Uuid::new_v4();
        let key_a = Uuid::new_v4();
        let key_b = Uuid::new_v4();
        let rows = fred_bob_rows(fred, bob, workflow, key_a, key_b);

        let resolved = resolve_model(&rows, &chain(fred, Some(workflow), None));
        assert_eq!(resolved.model.as_deref(), Some("C"));
        assert_eq!(resolved.key_id, Some(key_a));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Agent));

        let resolved = resolve_model(&rows, &chain(bob, Some(workflow), None));
        assert_eq!(resolved.model.as_deref(), Some("A"));
        assert_eq!(resolved.key_id, Some(key_a));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Agent));

        let resolved = resolve_model(&rows, &chain(fred, Some(workflow), Some("writing")));
        assert_eq!(resolved.model.as_deref(), Some("C"));
        assert_eq!(resolved.key_id, Some(key_a));

        let resolved = resolve_model(&rows, &chain(bob, Some(workflow), Some("writing")));
        assert_eq!(resolved.model.as_deref(), Some("A"));
        assert_eq!(resolved.key_id, Some(key_a));
    }

    #[test]
    fn resolve_model_unset_without_rows() {
        let agent = Uuid::new_v4();
        let resolved = resolve_model(&[], &chain(agent, None, None));
        assert_eq!(resolved.origin, SettingOrigin::Unset);
        assert_eq!(resolved.model, None);
        assert_eq!(resolved.key_id, None);
    }

    /// A model row without its key row at the same rank (impossible via the
    /// API, which enforces the pair at write time) defensively resolves Unset.
    #[test]
    fn resolve_model_broken_pair_defensively_unset() {
        let agent = Uuid::new_v4();
        let rows = vec![row(
            "agent.model",
            Value::from("C"),
            None,
            Some(agent),
            None,
            None,
        )];
        let resolved = resolve_model(&rows, &chain(agent, None, None));
        assert_eq!(resolved.origin, SettingOrigin::Unset);
        assert_eq!(resolved.model, None);
    }

    #[test]
    fn resolve_model_reads_fallback_from_the_winning_rank() {
        let agent = Uuid::new_v4();
        let key_a = Uuid::new_v4();
        let rows = vec![
            row(
                "agent.model",
                Value::from("C"),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.key",
                Value::from(key_a.to_string()),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.model.fallback",
                Value::from("C-mini"),
                None,
                Some(agent),
                None,
                None,
            ),
        ];
        let resolved = resolve_model(&rows, &chain(agent, None, None));
        assert_eq!(resolved.model.as_deref(), Some("C"));
        assert_eq!(resolved.fallback_model.as_deref(), Some("C-mini"));
        assert_eq!(resolved.key_id, Some(key_a));
    }

    /// Romain's resolved-endpoint contract: every rung is optional. A
    /// channel-only query resolves `limits.*` over channel → category →
    /// workspace; the agent row does not match (its rung is not provided) and
    /// the model family is `Unset` — a channel has no model setting.
    #[test]
    fn resolved_channel_only_query() {
        let category = Uuid::new_v4();
        let channel = Uuid::new_v4();
        let agent = Uuid::new_v4();
        let key_a = Uuid::new_v4();
        let mut rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(20_000),
                None,
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(50_000),
                Some(category),
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(5_000),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.model",
                Value::from("C"),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.key",
                Value::from(key_a.to_string()),
                None,
                Some(agent),
                None,
                None,
            ),
        ];
        let chain = Chain {
            category_id: Some(category),
            channel_id: Some(channel),
            agent_id: None,
            workflow_id: None,
            step_key: None,
        };
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(50_000)));
        assert_eq!(
            resolved.origin,
            SettingOrigin::Level(SettingLevel::Category)
        );
        let model = resolve_model(&rows, &chain);
        assert_eq!(model.origin, SettingOrigin::Unset);
        assert_eq!(model.model, None);
        rows.push(row(
            "limits.tool_output_chars",
            Value::from(8_000),
            Some(channel),
            None,
            None,
            None,
        ));
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(8_000)));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Channel));
    }

    /// An agent-only query resolves `limits.*` over agent → workspace and the
    /// model pair from the agent rank; channel rows do not match (their rung
    /// is not provided).
    #[test]
    fn resolved_agent_only_query() {
        let agent = Uuid::new_v4();
        let channel = Uuid::new_v4();
        let key_a = Uuid::new_v4();
        let rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(20_000),
                None,
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(8_000),
                Some(channel),
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(5_000),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.model",
                Value::from("C"),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.key",
                Value::from(key_a.to_string()),
                None,
                Some(agent),
                None,
                None,
            ),
        ];
        let chain = Chain {
            category_id: None,
            channel_id: None,
            agent_id: Some(agent),
            workflow_id: None,
            step_key: None,
        };
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(5_000)));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Agent));
        let model = resolve_model(&rows, &chain);
        assert_eq!(model.model.as_deref(), Some("C"));
        assert_eq!(model.key_id, Some(key_a));
        assert_eq!(model.origin, SettingOrigin::Level(SettingLevel::Agent));
        let rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(20_000),
                None,
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(8_000),
                Some(channel),
                None,
                None,
                None,
            ),
        ];
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(20_000)));
        assert_eq!(
            resolved.origin,
            SettingOrigin::Level(SettingLevel::Workspace)
        );
    }

    /// The full chain (every rung provided): the step row wins for `limits.*`
    /// and the model pair comes from the step rank.
    #[test]
    fn resolved_full_chain_step_wins() {
        let category = Uuid::new_v4();
        let channel = Uuid::new_v4();
        let agent = Uuid::new_v4();
        let workflow = Uuid::new_v4();
        let key_a = Uuid::new_v4();
        let key_b = Uuid::new_v4();
        let limits = |value: i64,
                      channel_id: Option<Uuid>,
                      agent_id: Option<Uuid>,
                      workflow_id: Option<Uuid>,
                      step_key: Option<&str>| {
            row(
                "limits.tool_output_chars",
                Value::from(value),
                channel_id,
                agent_id,
                workflow_id,
                step_key,
            )
        };
        let rows = vec![
            limits(20_000, None, None, None, None),
            limits(50_000, Some(category), None, None, None),
            limits(8_000, Some(channel), None, None, None),
            limits(5_000, None, Some(agent), None, None),
            limits(3_000, None, Some(agent), Some(workflow), None),
            limits(1_000, None, Some(agent), Some(workflow), Some("recherche")),
            row(
                "agent.model",
                Value::from("C"),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.key",
                Value::from(key_a.to_string()),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "step.model",
                Value::from("B"),
                None,
                Some(agent),
                Some(workflow),
                Some("recherche"),
            ),
            row(
                "step.key",
                Value::from(key_b.to_string()),
                None,
                Some(agent),
                Some(workflow),
                Some("recherche"),
            ),
        ];
        let chain = Chain {
            category_id: Some(category),
            channel_id: Some(channel),
            agent_id: Some(agent),
            workflow_id: Some(workflow),
            step_key: Some("recherche".to_string()),
        };
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(1_000)));
        assert_eq!(resolved.origin, SettingOrigin::Level(SettingLevel::Step));
        let model = resolve_model(&rows, &chain);
        assert_eq!(model.model.as_deref(), Some("B"));
        assert_eq!(model.key_id, Some(key_b));
        assert_eq!(model.origin, SettingOrigin::Level(SettingLevel::Step));
    }

    /// An empty query resolves at workspace level: the workspace rows win,
    /// agent and channel rows do not match, the model family is `Unset`.
    #[test]
    fn resolved_empty_query_is_workspace_level() {
        let agent = Uuid::new_v4();
        let channel = Uuid::new_v4();
        let key_a = Uuid::new_v4();
        let rows = vec![
            row(
                "limits.tool_output_chars",
                Value::from(20_000),
                None,
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(8_000),
                Some(channel),
                None,
                None,
                None,
            ),
            row(
                "limits.tool_output_chars",
                Value::from(5_000),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.model",
                Value::from("C"),
                None,
                Some(agent),
                None,
                None,
            ),
            row(
                "agent.key",
                Value::from(key_a.to_string()),
                None,
                Some(agent),
                None,
                None,
            ),
        ];
        let chain = Chain {
            category_id: None,
            channel_id: None,
            agent_id: None,
            workflow_id: None,
            step_key: None,
        };
        let resolved = resolve_key(&rows, &chain, SettingKey::LimitsToolOutputChars);
        assert_eq!(resolved.value, Some(Value::from(20_000)));
        assert_eq!(
            resolved.origin,
            SettingOrigin::Level(SettingLevel::Workspace)
        );
        let model = resolve_model(&rows, &chain);
        assert_eq!(model.origin, SettingOrigin::Unset);
        assert_eq!(model.model, None);
        assert_eq!(model.key_id, None);
    }
}
