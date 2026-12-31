//! The tools an agent acts with. The registry declares them - name, description,
//! argument schema, location, risk flags - and dispatches a call. The engine
//! knows no tool by name, which is what keeps a tool a self-contained module and
//! what the `tool_isolation` rule enforces.

mod ask_question;
mod list_channels;
mod list_members;
mod list_threads;
mod publish;
mod read_thread;

use uuid::Uuid;

use shared::model::ChatTool;
use shared::tool::{ToolResult, ToolSpec};
use shared::transcript::ToolCall;
use shared::types::Session;

use crate::routes::AppState;

/// What a tool did, or whom it waits for.
pub enum Outcome {
    /// The call is answered.
    Result(ToolResult),
    /// The call wrote in the workspace: the message is in the thread, and the
    /// engine knows the session said something without learning what a publish is.
    Published(ToolResult),
    /// The call needs a person: the session stops in `waiting_user` and the
    /// answer resolves the pending call. The text is what the person reads, and the
    /// tool decides it, not the engine. Such a call must stand alone in its turn,
    /// otherwise the engine answers it with an error instead.
    Waits(String),
}

/// What a tool may read: its own session, and the workspace that session is in.
/// Nothing else, so a tool cannot reach outside its scope by construction.
pub struct ToolContext<'a> {
    pub state: &'a AppState,
    pub session: &'a Session,
    pub tenant_id: Uuid,
    /// The execution this call belongs to. The publish guard is keyed by it in
    /// the transcript (a marker entry), not in process memory, so a relayed
    /// execution — a handover keeps the same id — still refuses a second
    /// message (docs/architecture-execution.md, D7).
    pub execution_id: Uuid,
    /// How much of its own output a tool may return, in characters, cut in the
    /// middle so the head and the tail both survive. Resolved once per execution
    /// from the `limits.tool_output_chars` rows (most specific rung of the
    /// session's chain wins): one cap for every tool, so a tool never has to
    /// decide how much the provider should read, and never reads a constant.
    pub tool_output_chars: usize,
}

/// The tool a session says something in the thread with, so a test can script it
/// without spelling a tool name.
#[cfg(test)]
pub use publish::NAME as PUBLISH_TOOL;

/// The tools a test scripts by name, so a test never spells one either.
#[cfg(test)]
pub use list_channels::NAME as LIST_CHANNELS_TOOL;
#[cfg(test)]
pub use list_members::NAME as LIST_MEMBERS_TOOL;
#[cfg(test)]
pub use list_threads::NAME as LIST_THREADS_TOOL;

/// The registry: every tool, in the order the provider receives them.
#[must_use]
pub fn specs() -> Vec<ToolSpec> {
    vec![
        read_thread::spec(),
        list_channels::spec(),
        list_threads::spec(),
        list_members::spec(),
        publish::spec(),
        ask_question::spec(),
    ]
}

/// The tools offered to the model for this turn.
#[must_use]
pub fn offered() -> Vec<ChatTool> {
    specs()
        .into_iter()
        .map(|spec| ChatTool {
            name: spec.name,
            description: spec.description,
            input_schema: spec.input_schema,
        })
        .collect()
}

/// Runs one call. A tool that does not exist, or an argument that does not make
/// sense, is a result like any other: the model reads it and fixes its call.
pub async fn dispatch(context: &ToolContext<'_>, call: &ToolCall) -> Outcome {
    match call.name.as_str() {
        read_thread::NAME => Outcome::Result(read_thread::run(context, &call.args).await),
        list_channels::NAME => Outcome::Result(list_channels::run(context, &call.args).await),
        list_threads::NAME => Outcome::Result(list_threads::run(context, &call.args).await),
        list_members::NAME => Outcome::Result(list_members::run(context, &call.args).await),
        publish::NAME => publish::run(context, &call.args).await,
        ask_question::NAME => ask_question::run(&call.args),
        _ => Outcome::Result(ToolResult::error(format!(
            "unknown tool \"{}\" (available: {})",
            call.name,
            specs()
                .iter()
                .map(|spec| spec.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_declares_a_unique_name_and_a_schema() {
        let specs = specs();
        assert_ne!(specs.len(), 0);
        let mut names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "two tools share a name");
        for spec in &specs {
            assert!(
                !spec.description.is_empty(),
                "{} has no description",
                spec.name
            );
            assert!(
                spec.input_schema.is_object(),
                "{} has no JSON schema",
                spec.name
            );
        }
    }

    #[test]
    fn the_offered_tools_carry_no_risk_flag() {
        let offered = offered();
        assert_eq!(offered.len(), specs().len());
        assert!(offered.iter().all(|tool| !tool.name.is_empty()));
    }
}
