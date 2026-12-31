//! Transcript of an agent session: the conversation the provider reads, in a
//! provider-neutral shape. One envelope serves both columns of `agent_sessions`:
//! `transcript` holds what the provider read, `pending_inputs` what the session
//! was told but has not integrated yet. Entries are frozen once written, so the
//! same prefix goes to the provider at every turn and keeps its cache valid.
//!
//! Invariants: an assistant entry with calls is immediately followed by the
//! results of those calls, in the same order; nothing is ever edited or removed;
//! the queue is drained into the transcript, never sent on its own. A session
//! that waits for a person may stop on open calls, and only at the very end.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::tool::ToolResult;

/// Version of the document format, bumped only when a change cannot be read as
/// it is written (compaction and re-projection ship a new one).
pub const TRANSCRIPT_VERSION: u16 = 1;

/// One call the assistant asked for. `args` stays structured: the projection
/// serializes it to the string a provider wants, the desktop renders it as a
/// form when the tool needs one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ToolCall {
    /// Identifier minted by the provider, opaque and only paired inside the
    /// transcript, which is what lets a session change provider between turns.
    pub id: String,
    pub name: String,
    #[schema(value_type = Object)]
    pub args: serde_json::Value,
}

/// The kind of an internal marker entry. Markers are bookkeeping the engine
/// writes about its own executions; they are never projected to a provider and
/// never rendered (docs/architecture-execution.md, D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarkerKind {
    /// The execution already published its one message in the thread.
    Published,
}

/// One entry of the conversation. `id` is the `message_id` when the entry came
/// from the thread and a fresh uuid otherwise: one field for provenance and
/// deduplication, so "already integrated?" is an id comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Entry {
    /// What a person told the session: a mention in the thread or a note
    /// written in the session itself.
    User {
        #[schema(value_type = uuid::Uuid)]
        id: Uuid,
        at: DateTime<Utc>,
        text: String,
    },
    /// A finished turn of the model. It enters the transcript only once the
    /// turn is complete: the text being written stays ephemeral, in the frames.
    Assistant {
        #[schema(value_type = uuid::Uuid)]
        id: Uuid,
        at: DateTime<Utc>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        calls: Vec<ToolCall>,
    },
    /// The outcome of one call, in the order the calls were made.
    Tool {
        #[schema(value_type = uuid::Uuid)]
        id: Uuid,
        at: DateTime<Utc>,
        call_id: String,
        name: String,
        content: String,
        is_error: bool,
    },
    /// Internal bookkeeping, exempt from the ordering invariants: the fact
    /// that an execution already published its message. Keyed by
    /// `execution_id` so a relayed execution — a handover keeps the same id
    /// (D5-b) — still sees the marker the dead incarnation wrote.
    Marker {
        #[schema(value_type = uuid::Uuid)]
        id: Uuid,
        at: DateTime<Utc>,
        #[schema(value_type = uuid::Uuid)]
        execution_id: Uuid,
        kind: MarkerKind,
    },
}

impl Entry {
    #[must_use]
    pub fn id(&self) -> Uuid {
        match self {
            Self::User { id, .. }
            | Self::Assistant { id, .. }
            | Self::Tool { id, .. }
            | Self::Marker { id, .. } => *id,
        }
    }

    #[must_use]
    pub fn at(&self) -> DateTime<Utc> {
        match self {
            Self::User { at, .. }
            | Self::Assistant { at, .. }
            | Self::Tool { at, .. }
            | Self::Marker { at, .. } => *at,
        }
    }

    #[must_use]
    pub fn role(&self) -> &'static str {
        match self {
            Self::User { .. } => "user",
            Self::Assistant { .. } => "assistant",
            Self::Tool { .. } => "tool",
            Self::Marker { .. } => "marker",
        }
    }
}

/// The document itself: what the provider read, or what waits for its turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Transcript {
    pub version: u16,
    pub entries: Vec<Entry>,
}

impl Default for Transcript {
    fn default() -> Self {
        Self {
            version: TRANSCRIPT_VERSION,
            entries: Vec::new(),
        }
    }
}

impl Transcript {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Checks the invariants the rest of the engine relies on. Called when a
    /// document comes back from the database, and by every test.
    ///
    /// A call still waiting is legal, but only as the last thing in the document:
    /// that is the shape of a session blocked on a question. Marker entries are
    /// internal bookkeeping and are transparent to every invariant: they are
    /// accepted anywhere and never break the pairing of calls and results.
    ///
    /// # Errors
    /// Returns the first broken invariant: unknown version, duplicated entry or
    /// call, unresolved call with something written after it, orphaned result,
    /// result out of order.
    pub fn validate(&self) -> Result<(), TranscriptError> {
        if self.version != TRANSCRIPT_VERSION {
            return Err(TranscriptError::UnsupportedVersion(self.version));
        }
        let mut entries: HashSet<Uuid> = HashSet::with_capacity(self.entries.len());
        for entry in &self.entries {
            if !entries.insert(entry.id()) {
                return Err(TranscriptError::DuplicateEntry(entry.id()));
            }
        }
        let mut calls: HashSet<&str> = HashSet::new();
        let mut index = 0;
        while let Some(entry) = self.entries.get(index) {
            match entry {
                Entry::Assistant {
                    calls: requested, ..
                } => {
                    for call in requested {
                        if !calls.insert(call.id.as_str()) {
                            return Err(TranscriptError::DuplicateCall(call.id.clone()));
                        }
                    }
                    let mut cursor = index + 1;
                    let mut answered = 0;
                    for call in requested {
                        loop {
                            match self.entries.get(cursor) {
                                Some(Entry::Marker { .. }) => cursor += 1,
                                Some(Entry::Tool { call_id, .. }) if call_id == &call.id => {
                                    answered += 1;
                                    cursor += 1;
                                    break;
                                }
                                Some(Entry::Tool { call_id, .. }) => {
                                    return Err(TranscriptError::OutOfOrderResult {
                                        expected: call.id.clone(),
                                        found: call_id.clone(),
                                    });
                                }
                                _ => break,
                            }
                        }
                    }
                    if let Some(open) = requested.get(answered) {
                        let rest = &self.entries[cursor..];
                        if rest
                            .iter()
                            .any(|entry| !matches!(entry, Entry::Marker { .. }))
                        {
                            return Err(TranscriptError::MissingResult(open.id.clone()));
                        }
                        index = self.entries.len();
                    } else {
                        index = cursor;
                    }
                }
                Entry::Tool { call_id, .. } => {
                    return Err(TranscriptError::OrphanResult(call_id.clone()));
                }
                Entry::User { .. } | Entry::Marker { .. } => index += 1,
            }
        }
        Ok(())
    }

    /// Calls waiting for a result, in the order they were made. A valid
    /// transcript only has unanswered calls at its very end.
    #[must_use]
    pub fn unanswered_calls(&self) -> Vec<&ToolCall> {
        let answered: HashSet<&str> = self
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Tool { call_id, .. } => Some(call_id.as_str()),
                Entry::User { .. } | Entry::Assistant { .. } | Entry::Marker { .. } => None,
            })
            .collect();
        self.entries
            .iter()
            .flat_map(|entry| match entry {
                Entry::Assistant { calls, .. } => calls.as_slice(),
                Entry::User { .. } | Entry::Tool { .. } | Entry::Marker { .. } => &[],
            })
            .filter(|call| !answered.contains(call.id.as_str()))
            .collect()
    }

    /// Whether an execution already published its message: the guard of the
    /// publish tool, read from the transcript instead of process memory, so a
    /// relayed execution (same `execution_id`) still refuses a second message
    /// (docs/architecture-execution.md, D7).
    #[must_use]
    pub fn has_published_marker(&self, execution_id: Uuid) -> bool {
        self.entries.iter().any(|entry| {
            matches!(
                entry,
                Entry::Marker {
                    execution_id: id,
                    kind: MarkerKind::Published,
                    ..
                } if *id == execution_id
            )
        })
    }

    /// Appends the result of a call. Results must arrive in the order the calls
    /// were made, which serial execution gives us; the name is read back from
    /// the call so a result is readable without a lookup.
    ///
    /// # Errors
    /// Refuses a call that is not the next one waiting (`UnknownCall`), or a
    /// result arriving before its turn (`OutOfOrderResult`).
    pub fn record_result(
        &mut self,
        call_id: &str,
        result: ToolResult,
        id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<(), TranscriptError> {
        let (resolved_id, name) = {
            let unanswered = self.unanswered_calls();
            match unanswered.first() {
                None => return Err(TranscriptError::UnknownCall(call_id.to_string())),
                Some(first) if first.id == call_id => (first.id.clone(), first.name.clone()),
                Some(first) => {
                    let expected = first.id.clone();
                    let known = unanswered.iter().any(|call| call.id == call_id);
                    return if known {
                        Err(TranscriptError::OutOfOrderResult {
                            expected,
                            found: call_id.to_string(),
                        })
                    } else {
                        Err(TranscriptError::UnknownCall(call_id.to_string()))
                    };
                }
            }
        };
        self.entries.push(Entry::Tool {
            id,
            at,
            call_id: resolved_id,
            name,
            content: result.content,
            is_error: result.is_error,
        });
        Ok(())
    }

    /// Closes every unanswered call with an error result, which restores the
    /// pairing after a stop or a restart. Returns how many calls were closed.
    pub fn close_unanswered(&mut self, reason: &str, at: DateTime<Utc>) -> usize {
        let calls: Vec<ToolCall> = self.unanswered_calls().into_iter().cloned().collect();
        let closed = calls.len();
        for call in calls {
            self.entries.push(Entry::Tool {
                id: Uuid::new_v4(),
                at,
                call_id: call.id,
                name: call.name,
                content: reason.to_string(),
                is_error: true,
            });
        }
        closed
    }

    /// Moves the whole queue into the transcript, in the order it was queued,
    /// and empties it. Called at the tool-call boundary, after the results.
    ///
    /// # Errors
    /// Refuses a queued entry that is not a `user` message (`NotAnInput`), and
    /// an entry the transcript already holds (`DuplicateEntry`).
    pub fn drain(&mut self, pending: &mut Transcript) -> Result<usize, TranscriptError> {
        let mut known: HashSet<Uuid> = self.entries.iter().map(Entry::id).collect();
        for entry in &pending.entries {
            if !matches!(entry, Entry::User { .. }) {
                return Err(TranscriptError::NotAnInput { role: entry.role() });
            }
            if !known.insert(entry.id()) {
                return Err(TranscriptError::DuplicateEntry(entry.id()));
            }
        }
        let drained = pending.entries.len();
        self.entries.append(&mut pending.entries);
        Ok(drained)
    }
}

/// Broken invariant of a transcript document.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TranscriptError {
    #[error("unsupported transcript version {0}")]
    UnsupportedVersion(u16),
    #[error("entry {0} is present twice")]
    DuplicateEntry(Uuid),
    #[error("tool call {0} is present twice")]
    DuplicateCall(String),
    #[error("tool call {0} has no result")]
    MissingResult(String),
    #[error("tool result {0} answers no call")]
    OrphanResult(String),
    #[error("tool result {found} arrived while {expected} was still waiting")]
    OutOfOrderResult { expected: String, found: String },
    #[error("no tool call {0} is waiting for a result")]
    UnknownCall(String),
    #[error("a queued input must be a user message, not {role}")]
    NotAnInput { role: &'static str },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(seconds, 0).unwrap()
    }

    fn call(id: &str, name: &str) -> ToolCall {
        ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            args: serde_json::json!({ "path": "." }),
        }
    }

    fn user(text: &str) -> Entry {
        Entry::User {
            id: Uuid::new_v4(),
            at: at(0),
            text: text.to_string(),
        }
    }

    fn result_entry(call_id: &str, name: &str) -> Entry {
        Entry::Tool {
            id: Uuid::new_v4(),
            at: at(9),
            call_id: call_id.to_string(),
            name: name.to_string(),
            content: "x".to_string(),
            is_error: false,
        }
    }

    fn asked(calls: Vec<ToolCall>) -> Transcript {
        let mut transcript = Transcript::new();
        transcript.entries.push(user("hello"));
        transcript.entries.push(Entry::Assistant {
            id: Uuid::new_v4(),
            at: at(1),
            text: "looking".to_string(),
            calls,
        });
        transcript
    }

    #[test]
    fn a_new_transcript_carries_the_current_version() {
        let transcript = Transcript::new();
        assert_eq!(transcript.version, TRANSCRIPT_VERSION);
        assert!(transcript.is_empty());
        assert!(transcript.validate().is_ok());
    }

    #[test]
    fn validate_refuses_an_unknown_version() {
        let mut transcript = Transcript::new();
        transcript.version = 99;
        assert_eq!(
            transcript.validate(),
            Err(TranscriptError::UnsupportedVersion(99))
        );
    }

    #[test]
    fn results_answer_their_calls_in_order() {
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "ask_question")]);
        transcript
            .record_result("c1", ToolResult::ok("first"), Uuid::new_v4(), at(2))
            .unwrap();
        transcript
            .record_result("c2", ToolResult::error("second"), Uuid::new_v4(), at(3))
            .unwrap();
        assert!(transcript.validate().is_ok());
        assert_eq!(transcript.unanswered_calls().len(), 0);
    }

    #[test]
    fn a_transcript_may_end_on_the_call_it_is_waiting_for() {
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "ask_question")]);
        transcript
            .record_result("c1", ToolResult::ok("only one"), Uuid::new_v4(), at(2))
            .unwrap();
        assert!(transcript.validate().is_ok(), "the session waits on c2");
        let unanswered: Vec<&str> = transcript
            .unanswered_calls()
            .into_iter()
            .map(|call| call.id.as_str())
            .collect();
        assert_eq!(unanswered, vec!["c2"]);
    }

    #[test]
    fn validate_refuses_an_open_call_with_something_written_after_it() {
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "ask_question")]);
        transcript
            .record_result("c1", ToolResult::ok("only one"), Uuid::new_v4(), at(2))
            .unwrap();
        transcript.entries.push(user("are you there?"));
        assert_eq!(
            transcript.validate(),
            Err(TranscriptError::MissingResult("c2".to_string()))
        );
    }

    #[test]
    fn validate_refuses_a_result_without_call() {
        let mut transcript = Transcript::new();
        transcript.entries.push(result_entry("c9", "read_thread"));
        assert_eq!(
            transcript.validate(),
            Err(TranscriptError::OrphanResult("c9".to_string()))
        );
    }

    #[test]
    fn validate_refuses_results_out_of_order() {
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "read_thread")]);
        transcript.entries.push(result_entry("c2", "read_thread"));
        transcript.entries.push(result_entry("c1", "read_thread"));
        assert_eq!(
            transcript.validate(),
            Err(TranscriptError::OutOfOrderResult {
                expected: "c1".to_string(),
                found: "c2".to_string(),
            })
        );
    }

    #[test]
    fn validate_refuses_a_duplicated_entry() {
        let mut transcript = Transcript::new();
        let entry = user("hello");
        transcript.entries.push(entry.clone());
        transcript.entries.push(entry);
        let duplicated = transcript.entries[0].id();
        assert_eq!(
            transcript.validate(),
            Err(TranscriptError::DuplicateEntry(duplicated))
        );
    }

    #[test]
    fn validate_refuses_a_duplicated_call() {
        let mut transcript = asked(vec![call("c1", "read_thread")]);
        transcript.entries.push(result_entry("c1", "read_thread"));
        transcript.entries.push(Entry::Assistant {
            id: Uuid::new_v4(),
            at: at(2),
            text: String::new(),
            calls: vec![call("c1", "read_thread")],
        });
        transcript.entries.push(result_entry("c1", "read_thread"));
        assert_eq!(
            transcript.validate(),
            Err(TranscriptError::DuplicateCall("c1".to_string()))
        );
    }

    #[test]
    fn unanswered_calls_lists_only_what_still_waits() {
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "read_thread")]);
        transcript
            .record_result("c1", ToolResult::ok("done"), Uuid::new_v4(), at(2))
            .unwrap();
        let unanswered: Vec<&str> = transcript
            .unanswered_calls()
            .into_iter()
            .map(|call| call.id.as_str())
            .collect();
        assert_eq!(unanswered, vec!["c2"]);
    }

    #[test]
    fn record_result_refuses_a_result_out_of_order() {
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "read_thread")]);
        assert_eq!(
            transcript.record_result("c2", ToolResult::ok("x"), Uuid::new_v4(), at(2)),
            Err(TranscriptError::OutOfOrderResult {
                expected: "c1".to_string(),
                found: "c2".to_string(),
            })
        );
        assert_eq!(transcript.entries.len(), 2);
    }

    #[test]
    fn record_result_refuses_an_unknown_call() {
        let mut transcript = asked(vec![call("c1", "read_thread")]);
        assert_eq!(
            transcript.record_result("nope", ToolResult::ok("x"), Uuid::new_v4(), at(2)),
            Err(TranscriptError::UnknownCall("nope".to_string()))
        );
        let mut empty = Transcript::new();
        assert_eq!(
            empty.record_result("c1", ToolResult::ok("x"), Uuid::new_v4(), at(2)),
            Err(TranscriptError::UnknownCall("c1".to_string()))
        );
    }

    #[test]
    fn close_unanswered_answers_what_a_stop_left_open() {
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "ask_question")]);
        assert_eq!(transcript.unanswered_calls().len(), 2, "both calls wait");
        let closed = transcript.close_unanswered("cancelled", at(4));
        assert_eq!(closed, 2);
        assert!(transcript.validate().is_ok());
        assert_eq!(transcript.unanswered_calls().len(), 0);
        let results: Vec<&Entry> = transcript.entries.iter().skip(2).collect();
        for (result, expected) in results.iter().zip(["c1", "c2"]) {
            let Entry::Tool {
                call_id,
                content,
                is_error,
                at: when,
                ..
            } = result
            else {
                panic!("a closed call is a tool entry");
            };
            assert_eq!(call_id, expected);
            assert_eq!(content, "cancelled");
            assert!(is_error);
            assert_eq!(*when, at(4));
        }
        assert_eq!(transcript.close_unanswered("again", at(5)), 0);
    }

    #[test]
    fn drain_moves_the_queue_after_the_results() {
        let mut transcript = asked(vec![call("c1", "read_thread")]);
        transcript
            .record_result("c1", ToolResult::ok("done"), Uuid::new_v4(), at(2))
            .unwrap();
        let mut pending = Transcript::new();
        pending.entries.push(user("first"));
        pending.entries.push(user("second"));
        assert_eq!(transcript.drain(&mut pending).unwrap(), 2);
        assert!(pending.is_empty());
        let roles: Vec<&str> = transcript.entries.iter().map(Entry::role).collect();
        assert_eq!(roles, vec!["user", "assistant", "tool", "user", "user"]);
        let texts: Vec<&str> = transcript.entries[3..]
            .iter()
            .filter_map(|entry| match entry {
                Entry::User { text, .. } => Some(text.as_str()),
                Entry::Assistant { .. } | Entry::Tool { .. } | Entry::Marker { .. } => None,
            })
            .collect();
        assert_eq!(texts, vec!["first", "second"], "the queue keeps its order");
        assert!(transcript.validate().is_ok());
    }

    #[test]
    fn draining_an_empty_queue_changes_nothing() {
        let mut transcript = asked(vec![call("c1", "read_thread")]);
        transcript
            .record_result("c1", ToolResult::ok("done"), Uuid::new_v4(), at(2))
            .unwrap();
        let before = transcript.clone();
        let mut pending = Transcript::new();
        assert_eq!(transcript.drain(&mut pending).unwrap(), 0);
        assert_eq!(transcript.drain(&mut pending).unwrap(), 0);
        assert_eq!(transcript, before);
    }

    #[test]
    fn drain_refuses_an_input_that_is_not_a_message() {
        let mut transcript = Transcript::new();
        let mut pending = Transcript::new();
        pending.entries.push(Entry::Assistant {
            id: Uuid::new_v4(),
            at: at(0),
            text: "hi".to_string(),
            calls: Vec::new(),
        });
        assert_eq!(
            transcript.drain(&mut pending),
            Err(TranscriptError::NotAnInput { role: "assistant" })
        );
        assert_eq!(pending.entries.len(), 1, "nothing leaves a refused queue");
    }

    #[test]
    fn drain_refuses_an_input_already_integrated() {
        let mut transcript = Transcript::new();
        let entry = user("hello");
        transcript.entries.push(entry.clone());
        let mut pending = Transcript::new();
        pending.entries.push(entry.clone());
        let id = entry.id();
        assert_eq!(
            transcript.drain(&mut pending),
            Err(TranscriptError::DuplicateEntry(id))
        );
    }

    #[test]
    fn an_entry_serializes_with_its_role() {
        let entry = Entry::User {
            id: Uuid::new_v4(),
            at: at(0),
            text: "hi".to_string(),
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["role"], "user");
        assert_eq!(json["text"], "hi");
        let back: Entry = serde_json::from_value(json).unwrap();
        assert_eq!(back, entry);
    }

    #[test]
    fn an_assistant_entry_keeps_its_args_structured() {
        let entry = Entry::Assistant {
            id: Uuid::new_v4(),
            at: at(0),
            text: String::new(),
            calls: vec![call("c1", "read_thread")],
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["role"], "assistant");
        assert!(
            json.get("text").is_none(),
            "an empty text stays off the wire"
        );
        assert_eq!(json["calls"][0]["args"]["path"], ".");
        let back: Entry = serde_json::from_value(json).unwrap();
        assert_eq!(back, entry);
    }

    #[test]
    fn a_transcript_round_trips_through_json() {
        let mut transcript = asked(vec![call("c1", "read_thread")]);
        transcript
            .record_result("c1", ToolResult::ok("done"), Uuid::new_v4(), at(2))
            .unwrap();
        let json = serde_json::to_string(&transcript).unwrap();
        let back: Transcript = serde_json::from_str(&json).unwrap();
        assert_eq!(back, transcript);
        assert!(back.validate().is_ok());
    }

    fn marker(execution_id: Uuid) -> Entry {
        Entry::Marker {
            id: Uuid::new_v4(),
            at: at(5),
            execution_id,
            kind: MarkerKind::Published,
        }
    }

    #[test]
    fn a_marker_serializes_with_its_role_and_round_trips() {
        let execution_id = Uuid::new_v4();
        let entry = marker(execution_id);
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["role"], "marker");
        assert_eq!(json["kind"], "published");
        assert_eq!(json["execution_id"], serde_json::json!(execution_id));
        let back: Entry = serde_json::from_value(json).unwrap();
        assert_eq!(back, entry);
        assert_eq!(back.role(), "marker");
    }

    #[test]
    fn validate_accepts_markers_anywhere() {
        let execution_id = Uuid::new_v4();
        let mut transcript = asked(vec![call("c1", "read_thread"), call("c2", "read_thread")]);
        transcript.entries.insert(1, marker(execution_id));
        transcript
            .record_result("c1", ToolResult::ok("first"), Uuid::new_v4(), at(2))
            .unwrap();
        transcript.entries.insert(3, marker(execution_id));
        transcript
            .record_result("c2", ToolResult::ok("second"), Uuid::new_v4(), at(3))
            .unwrap();
        transcript.entries.push(marker(execution_id));
        assert!(
            transcript.validate().is_ok(),
            "markers between the calls and their results, and at the end: {:?}",
            transcript.validate()
        );
    }

    #[test]
    fn validate_accepts_a_marker_after_an_open_call() {
        let mut transcript = asked(vec![call("c1", "read_thread")]);
        transcript.entries.push(marker(Uuid::new_v4()));
        assert!(transcript.validate().is_ok());
        assert_eq!(transcript.unanswered_calls().len(), 1);
    }

    #[test]
    fn the_published_marker_is_keyed_by_the_execution_id() {
        let execution_id = Uuid::new_v4();
        let mut transcript = Transcript::new();
        assert!(!transcript.has_published_marker(execution_id));
        transcript.entries.push(marker(execution_id));
        assert!(transcript.has_published_marker(execution_id));
        assert!(
            !transcript.has_published_marker(Uuid::new_v4()),
            "another execution is not guarded by this marker"
        );
    }
}
