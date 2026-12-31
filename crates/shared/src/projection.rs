//! Projection of a session transcript onto the neutral request a provider
//! receives. A pure function of the transcript and of what the session knows
//! about itself: no clock and no fresh identifier, so the same session projects
//! to the same prompt at every turn and the provider's prefix cache stays valid.
//!
//! The neutral shape is what lets a session change provider between turns: an
//! `assistant` entry with N calls and its N results project to N `tool_calls`
//! plus N `tool` messages here, and to N `tool_use` blocks plus one user message
//! holding N `tool_result` blocks on Anthropic. The system message also moves
//! out of the array there, which is a projection detail, not a stored one.

use crate::model::{ChatMessage, ChatRequest, ChatTool, ChatToolCall};
use crate::transcript::{Entry, ToolCall, Transcript};
use uuid::Uuid;

/// The framework rule of every session: the work happens in the session, the
/// verdict happens in the thread. Condensed is asked for, never imposed: a limit
/// on the message would lose the audit somebody asked for.
const PUBLISH_RULE: &str = "Your session is private: nobody reads it. What the people in the thread must know, you say there with the tool that writes in it, in one message per execution: your conclusion, a decision you need, a result somebody waited for. Be condensed - complete, but tight, the way a colleague writes. Never narrate what you are doing, and never repeat yourself. A person may ask for something long, an audit or a report: produce all of it, and let the one message carry it.";

/// How a mention is written and copied. An id is an identifier to copy, not a
/// concept to reason about: the model must never invent one, nor pick its own.
const MENTION_RULE: &str = "Mentions are written `<@uuid>`. When you mention a person or another agent, copy the `<@uuid>` that introduces their messages, never the `<@uuid>` inside a message text, and never your own.";

/// What an automatic wake is told: it was started without a destination.
const NO_DESTINATION_RULE: &str =
    "You have no destination yet: your first task is to determine where you work.";

/// How a failed result reaches a model whose format has no error flag.
const ERROR_PREFIX: &str = "error: ";

/// Everything the projection needs from the session besides its transcript. All
/// of it is stable for the life of the session: a timestamp or a volatile
/// identifier added here would cost one full re-read of the transcript on every
/// turn, on every provider that caches its prefix.
pub struct SessionPrompt<'a> {
    /// The instructions the session was born with, stored on its row: identity,
    /// mission, rules. Assembled once, never reassembled, so editing an agent
    /// never re-instructs a session that already exists.
    pub instructions: &'a str,
    /// Where the session publishes, once it knows, in words: context the model
    /// reads, never an address it resolves. The session row already carries
    /// `channel_id` and `thread_root_id`, so the publish tool writes into its own
    /// thread without an argument and two threads of the same title cannot be
    /// confused. A model that must really choose gets the identifiers from a
    /// tool result. This line is context, not instruction, so it is not frozen:
    /// a session born without a thread must be able to acquire one.
    pub destination: Option<&'a str>,
    pub model: &'a str,
    pub max_tokens: u32,
    /// The tools offered for this turn, from the registry.
    pub tools: Vec<ChatTool>,
}

/// The instructions a session is born with: who it is, what its mission is, and
/// the rules of the house. Pure and deterministic - same agent, same mission,
/// same text - so it can be assembled once and stored on the session row.
#[must_use]
pub fn frozen_instructions(agent_id: Uuid, agent_name: &str, mission: &str) -> String {
    let mut parts = Vec::with_capacity(4);
    parts.push(format!(
        "You are the agent <@{agent_id}>, named \"{}\".",
        agent_name.trim()
    ));
    if !mission.trim().is_empty() {
        parts.push(mission.trim().to_string());
    }
    parts.push(PUBLISH_RULE.to_string());
    parts.push(MENTION_RULE.to_string());
    parts.join("\n\n")
}

/// A correlation label for the instructions of a session: stable, dependency
/// free, and never a security hash. It lets an event say which instructions an
/// execution ran under without carrying the text itself.
#[must_use]
pub fn instructions_fingerprint(instructions: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in instructions.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Builds the request the provider receives: the system message assembled from
/// what the session knows, then the transcript, entry by entry. Marker entries
/// are internal bookkeeping and never reach the provider (D7).
#[must_use]
pub fn project(transcript: &Transcript, prompt: &SessionPrompt) -> ChatRequest {
    let mut messages = Vec::with_capacity(transcript.entries.len() + 1);
    messages.push(ChatMessage::system(system_text(prompt)));
    messages.extend(transcript.entries.iter().filter_map(message_of));
    ChatRequest {
        model: prompt.model.to_string(),
        messages,
        max_tokens: prompt.max_tokens,
        tools: prompt.tools.clone(),
    }
}

/// The system message of one turn: the frozen instructions, then the destination
/// line, which is context derived from the session row rather than instruction.
fn system_text(prompt: &SessionPrompt) -> String {
    let destination = match prompt.destination {
        Some(destination) => format!("You work in {destination}."),
        None => NO_DESTINATION_RULE.to_string(),
    };
    format!("{}\n\n{destination}", prompt.instructions)
}

fn message_of(entry: &Entry) -> Option<ChatMessage> {
    match entry {
        Entry::User { text, .. } => Some(ChatMessage::user(text)),
        Entry::Assistant { text, calls, .. } => Some(ChatMessage::assistant(
            text,
            calls.iter().map(call_of).collect(),
        )),
        Entry::Tool {
            call_id,
            content,
            is_error,
            ..
        } => Some(ChatMessage::tool(
            call_id,
            if *is_error {
                format!("{ERROR_PREFIX}{content}")
            } else {
                content.clone()
            },
        )),
        Entry::Marker { .. } => None,
    }
}

fn call_of(call: &ToolCall) -> ChatToolCall {
    ChatToolCall {
        id: call.id.clone(),
        name: call.name.clone(),
        arguments: call.args.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::ToolResult;
    use chrono::{DateTime, Utc};
    use serde_json::json;
    use uuid::Uuid;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(seconds, 0).unwrap()
    }

    fn call(id: &str, name: &str, args: serde_json::Value) -> ToolCall {
        ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            args,
        }
    }

    fn instructions() -> String {
        frozen_instructions(
            Uuid::parse_str("01a28484-1e3a-767e-a0bc-3e36805d9179").expect("an agent id"),
            "poet",
            "You watch the deployments.",
        )
    }

    fn prompt() -> SessionPrompt<'static> {
        SessionPrompt {
            instructions: Box::leak(instructions().into_boxed_str()),
            destination: Some(
                "#infra, thread started by user <@01a25f89-e710-7a34-aef8-b58581ea0d26>",
            ),
            model: "mistral-large-latest",
            max_tokens: 512,
            tools: Vec::new(),
        }
    }

    fn transcript_with_two_calls() -> Transcript {
        let mut transcript = Transcript::new();
        transcript.entries.push(Entry::User {
            id: Uuid::new_v4(),
            at: at(0),
            text: "which service is down?".to_string(),
        });
        transcript.entries.push(Entry::Assistant {
            id: Uuid::new_v4(),
            at: at(1),
            text: "Let me look.".to_string(),
            calls: vec![
                call("call_a", "read_thread", json!({ "path": "docs" })),
                call(
                    "call_b",
                    "ask_question",
                    json!({ "question": "prod or staging?" }),
                ),
            ],
        });
        transcript
            .record_result("call_a", ToolResult::ok("the docs"), Uuid::new_v4(), at(2))
            .unwrap();
        transcript
            .record_result(
                "call_b",
                ToolResult::error("no answer yet"),
                Uuid::new_v4(),
                at(3),
            )
            .unwrap();
        transcript
    }

    #[test]
    fn the_system_message_comes_first_and_the_transcript_follows() {
        let mut transcript = Transcript::new();
        transcript.entries.push(Entry::User {
            id: Uuid::new_v4(),
            at: at(0),
            text: "hello".to_string(),
        });
        let request = project(&transcript, &prompt());
        assert_eq!(request.model, "mistral-large-latest");
        assert_eq!(request.max_tokens, 512);
        assert_eq!(request.messages.len(), 2);
        assert_eq!(request.messages[0].role, "system");
        assert_eq!(request.messages[1].role, "user");
        assert_eq!(request.messages[1].content, "hello");
    }

    #[test]
    fn the_system_text_holds_the_frozen_instructions_and_the_destination() {
        let request = project(&Transcript::new(), &prompt());
        assert_eq!(
            request.messages[0].content,
            format!(
                "{}\n\nYou work in #infra, thread started by user <@01a25f89-e710-7a34-aef8-b58581ea0d26>.",
                instructions()
            )
        );
    }

    #[test]
    fn the_instructions_name_the_agent_its_mission_and_the_rules() {
        let text = instructions();
        assert!(
            text.starts_with(
                "You are the agent <@01a28484-1e3a-767e-a0bc-3e36805d9179>, named \"poet\"."
            ),
            "the model must know which agent it is: {text}"
        );
        assert!(text.contains("You watch the deployments."));
        assert!(text.contains(PUBLISH_RULE));
        assert!(text.contains(MENTION_RULE));
    }

    #[test]
    fn an_empty_mission_sends_no_mission_line() {
        let text = frozen_instructions(Uuid::new_v4(), "poet", "   ");
        assert_eq!(
            text.matches("\n\n").count(),
            2,
            "identity, publish rule, mention rule: no blank mission line"
        );
    }

    #[test]
    fn the_fingerprint_is_stable_and_changes_with_the_text() {
        let first = instructions_fingerprint(&instructions());
        assert_eq!(first, instructions_fingerprint(&instructions()));
        assert_eq!(first.len(), 16);
        assert_ne!(
            first,
            instructions_fingerprint(&format!("{}\nanother rule", instructions()))
        );
    }

    #[test]
    fn a_session_without_destination_is_told_to_find_one() {
        let mut prompt = prompt();
        prompt.destination = None;
        let request = project(&Transcript::new(), &prompt);
        assert_eq!(
            request.messages[0].content,
            format!("{}\n\n{NO_DESTINATION_RULE}", instructions())
        );
    }

    #[test]
    fn an_assistant_turn_becomes_calls_with_serialized_arguments() {
        let request = project(&transcript_with_two_calls(), &prompt());
        let assistant = &request.messages[2];
        assert_eq!(assistant.role, "assistant");
        assert_eq!(assistant.content, "Let me look.");
        assert_eq!(assistant.tool_calls.len(), 2);
        assert_eq!(assistant.tool_calls[0].id, "call_a");
        assert_eq!(assistant.tool_calls[0].name, "read_thread");
        assert_eq!(assistant.tool_calls[0].arguments, "{\"path\":\"docs\"}");
        assert_eq!(assistant.tool_calls[1].name, "ask_question");
    }

    #[test]
    fn a_result_becomes_a_tool_message_paired_by_call_id() {
        let request = project(&transcript_with_two_calls(), &prompt());
        assert_eq!(request.messages.len(), 5);
        assert_eq!(request.messages[3].role, "tool");
        assert_eq!(request.messages[3].tool_call_id.as_deref(), Some("call_a"));
        assert_eq!(request.messages[3].content, "the docs");
        assert_eq!(request.messages[4].tool_call_id.as_deref(), Some("call_b"));
        assert_eq!(
            request.messages[4].content,
            format!("{ERROR_PREFIX}no answer yet"),
            "a provider without an error flag still reads a failure as one"
        );
    }

    #[test]
    fn the_queue_never_reaches_the_provider() {
        let mut pending = Transcript::new();
        pending.entries.push(Entry::User {
            id: Uuid::new_v4(),
            at: at(9),
            text: "SECRET_PENDING_NOTE".to_string(),
        });
        let request = project(&transcript_with_two_calls(), &prompt());
        let serialized = serde_json::to_string(&request).unwrap();
        assert!(!serialized.contains("SECRET_PENDING_NOTE"));
        assert_eq!(
            request.messages.len(),
            5,
            "only the transcript is projected"
        );
    }

    #[test]
    fn a_marker_never_reaches_the_provider() {
        let mut transcript = transcript_with_two_calls();
        transcript.entries.push(Entry::Marker {
            id: Uuid::new_v4(),
            at: at(4),
            execution_id: Uuid::new_v4(),
            kind: crate::transcript::MarkerKind::Published,
        });
        let request = project(&transcript, &prompt());
        assert_eq!(
            request.messages.len(),
            5,
            "the marker projects to no message at all"
        );
        let serialized = serde_json::to_string(&request).unwrap();
        assert!(!serialized.contains("marker"));
        assert!(!serialized.contains("published"));
    }

    #[test]
    fn the_same_transcript_projects_to_the_same_request() {
        let transcript = transcript_with_two_calls();
        let first = serde_json::to_value(project(&transcript, &prompt())).unwrap();
        let second = serde_json::to_value(project(&transcript, &prompt())).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn the_tools_of_the_turn_travel_with_the_request() {
        let mut prompt = prompt();
        prompt.tools = vec![ChatTool {
            name: "read_thread".to_string(),
            description: "Read a thread.".to_string(),
            input_schema: json!({ "type": "object" }),
        }];
        let request = project(&Transcript::new(), &prompt);
        assert_eq!(request.tools.len(), 1);
        assert_eq!(request.tools[0].name, "read_thread");
    }
}
