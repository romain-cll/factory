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

/// The framework rule of every session: the work happens in the session, the
/// verdict happens in the thread. Condensed is asked for, never imposed: a limit
/// on the message would lose the audit somebody asked for.
const PUBLISH_RULE: &str = "Your session is private: nobody reads it. What the people in the thread must know, you say there with the tool that writes in it, in one message per execution: your conclusion, a decision you need, a result somebody waited for. Be condensed - complete, but tight, the way a colleague writes. Never narrate what you are doing, and never repeat yourself. A person may ask for something long, an audit or a report: produce all of it, and let the one message carry it.";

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
    /// The agent's mission, the first thing the model reads. Empty sends none.
    pub mission: &'a str,
    /// Where the session publishes, once it knows, in words: context the model
    /// reads, never an address it resolves. The session row already carries
    /// `channel_id` and `thread_root_id`, so the publish tool writes into its own
    /// thread without an argument and two threads of the same title cannot be
    /// confused. A model that must really choose gets the identifiers from a
    /// tool result.
    pub destination: Option<&'a str>,
    pub model: &'a str,
    pub max_tokens: u32,
    /// The tools offered for this turn, from the registry.
    pub tools: Vec<ChatTool>,
}

/// Builds the request the provider receives: the system message assembled from
/// what the session knows, then the transcript, entry by entry.
#[must_use]
pub fn project(transcript: &Transcript, prompt: &SessionPrompt) -> ChatRequest {
    let mut messages = Vec::with_capacity(transcript.entries.len() + 1);
    messages.push(ChatMessage::system(system_text(prompt)));
    messages.extend(transcript.entries.iter().map(message_of));
    ChatRequest {
        model: prompt.model.to_string(),
        messages,
        max_tokens: prompt.max_tokens,
        tools: prompt.tools.clone(),
    }
}

/// The assembled system prompt. Deterministic by construction: same mission,
/// same destination, same text.
fn system_text(prompt: &SessionPrompt) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(3);
    if !prompt.mission.trim().is_empty() {
        parts.push(prompt.mission.trim().to_string());
    }
    parts.push(match prompt.destination {
        Some(destination) => format!("You work in {destination}."),
        None => NO_DESTINATION_RULE.to_string(),
    });
    parts.push(PUBLISH_RULE.to_string());
    parts.join("\n\n")
}

fn message_of(entry: &Entry) -> ChatMessage {
    match entry {
        Entry::User { text, .. } => ChatMessage::user(text),
        Entry::Assistant { text, calls, .. } => {
            ChatMessage::assistant(text, calls.iter().map(call_of).collect())
        }
        Entry::Tool {
            call_id,
            content,
            is_error,
            ..
        } => ChatMessage::tool(
            call_id,
            if *is_error {
                format!("{ERROR_PREFIX}{content}")
            } else {
                content.clone()
            },
        ),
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

    fn prompt() -> SessionPrompt<'static> {
        SessionPrompt {
            mission: "You watch the deployments.",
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
    fn the_system_text_holds_the_mission_the_destination_and_the_publish_rule() {
        let request = project(&Transcript::new(), &prompt());
        assert_eq!(
            request.messages[0].content,
            format!(
                "You watch the deployments.\n\nYou work in #infra, thread started by user <@01a25f89-e710-7a34-aef8-b58581ea0d26>.\n\n{PUBLISH_RULE}"
            )
        );
    }

    #[test]
    fn a_session_without_destination_is_told_to_find_one() {
        let mut prompt = prompt();
        prompt.destination = None;
        prompt.mission = "   ";
        let request = project(&Transcript::new(), &prompt);
        assert_eq!(
            request.messages[0].content,
            format!("{NO_DESTINATION_RULE}\n\n{PUBLISH_RULE}")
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
