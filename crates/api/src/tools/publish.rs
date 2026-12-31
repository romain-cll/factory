//! `publish`: what the workspace reads. A session is private, so the only way a
//! person learns something is a message in the thread. The destination is never an
//! argument: the session row already carries the thread it belongs to. The message
//! has no size limit - an audit has to fit in it - and concision is asked for, not
//! enforced: one execution says one thing, in one message. The tool keeps its own
//! rules and posts through the shared service (`crate::messages`), so a mention in
//! the message wakes the mentioned agents exactly like a human post does.
//!
//! The one-message-per-execution guard is a transcript fact, not process memory
//! (docs/architecture-execution.md, D7): the tool writes a `marker` entry keyed by
//! the `execution_id` in the same transaction as the message insert, under the
//! session row lock. A relayed execution keeps its `execution_id`, so it still
//! sees the marker the dead incarnation wrote and refuses a second message.

use chrono::Utc;
use serde_json::{json, Value};
use sqlx::types::Json;
use uuid::Uuid;

use shared::error::{AppError, ErrorCode};
use shared::tool::{ToolFlags, ToolLocation, ToolResult, ToolSpec};
use shared::transcript::{Entry, MarkerKind, Transcript};

use crate::messages::{self, Author, NewMessage};

use super::{Outcome, ToolContext};

pub const NAME: &str = "publish";

#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME.to_string(),
        description: "Say in the thread you work in what the people there must know: your conclusion, a result somebody waited for, a decision you need. One message per execution, so let it carry everything that matters. Be condensed: complete, but tight, the way a colleague writes between two other messages. Never narrate your work - nobody reads your session. Call it once, when your answer is ready, just before you finish.".to_string(),
        location: ToolLocation::Server,
        input_schema: json!({
            "type": "object",
            "properties": {
                "message": {
                    "type": "string",
                    "minLength": 1,
                    "description": "The message, in the language of the thread, without any preamble."
                }
            },
            "required": ["message"],
            "additionalProperties": false
        }),
        flags: ToolFlags::none(),
    }
}

/// The message as it may be written, or the result that tells the model to fix its
/// call. Everything is checked here, before any row is touched.
fn check_arguments(args: &Value) -> Result<String, ToolResult> {
    let Some(object) = args.as_object() else {
        return Err(ToolResult::error("the arguments must be a JSON object"));
    };
    for key in object.keys() {
        if key != "message" {
            return Err(ToolResult::error(format!(
                "unknown argument \"{key}\" (only \"message\" is accepted)"
            )));
        }
    }
    let Some(message) = object.get("message").and_then(Value::as_str) else {
        return Err(ToolResult::error("the message is missing"));
    };
    let message = message.trim();
    if message.is_empty() {
        return Err(ToolResult::error("the message is empty"));
    }
    Ok(message.to_string())
}

/// The destination as the session row states it: the tool's own rule, checked
/// before anything is written. The thread the session works in, or the error
/// that says why there is none.
fn destination(context: &ToolContext<'_>) -> Result<(Uuid, Uuid), AppError> {
    let Some(channel_id) = context.session.channel_id else {
        return Err(AppError::coded(
            ErrorCode::MissingDestination,
            409,
            format!("session {} has no destination", context.session.id),
        ));
    };
    let Some(thread_root_id) = context.session.thread_root_id else {
        return Err(AppError::coded(
            ErrorCode::MissingDestination,
            409,
            format!("session {} has no thread to answer in", context.session.id),
        ));
    };
    Ok((channel_id, thread_root_id))
}

/// Why a publish did not happen.
enum Refused {
    /// The execution already published: the marker is in the transcript.
    AlreadyPublished,
    /// The message could not be written.
    Failed(AppError),
}

/// Checks the message, then writes it in the thread of the session through the
/// shared posting service, with the marker of this execution in the same
/// transaction. An execution that already spoke is answered with an error
/// result, not a second message.
pub async fn run(context: &ToolContext<'_>, args: &Value) -> Outcome {
    let message = match check_arguments(args) {
        Ok(message) => message,
        Err(refused) => return Outcome::Result(refused),
    };
    let (channel_id, thread_root_id) = match destination(context) {
        Ok(destination) => destination,
        Err(error) => {
            return Outcome::Result(ToolResult::error(format!(
                "the message could not be published: {error}"
            )));
        }
    };
    match write(context, channel_id, thread_root_id, &message).await {
        Ok(posted) => {
            messages::announce(context.state, &posted).await;
            Outcome::Published(ToolResult::ok("published"))
        }
        Err(Refused::AlreadyPublished) => Outcome::Result(ToolResult::error(
            "this execution already published its message: one execution says one thing, in one message. Do not call this tool again: finish your turn.",
        )),
        Err(Refused::Failed(error)) => Outcome::Result(ToolResult::error(format!(
            "the message could not be published: {error}"
        ))),
    }
}

/// The message insert and the marker write, in one transaction under the session
/// row lock: a committed message always carries its marker, and a concurrent
/// publish of the same execution sees the marker before it writes.
async fn write(
    context: &ToolContext<'_>,
    channel_id: Uuid,
    thread_root_id: Uuid,
    message: &str,
) -> Result<messages::Posted, Refused> {
    let mut tx = context
        .state
        .pool
        .begin()
        .await
        .map_err(|error| Refused::Failed(AppError::Database(error)))?;
    let row = sqlx::query!(
        r#"SELECT transcript AS "transcript: Json<Transcript>"
           FROM agent_sessions WHERE id = $1 AND tenant_id = $2 FOR UPDATE"#,
        context.session.id,
        context.tenant_id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| Refused::Failed(AppError::Database(error)))?
    .ok_or_else(|| {
        Refused::Failed(AppError::coded(
            ErrorCode::SessionNotFound,
            404,
            format!("session {} not found", context.session.id),
        ))
    })?;
    let mut transcript = row.transcript.0;
    if transcript.has_published_marker(context.execution_id) {
        return Err(Refused::AlreadyPublished);
    }
    let posted = messages::post(
        &mut tx,
        &context.state.queue,
        context.tenant_id,
        NewMessage {
            channel_id,
            thread_root_id: Some(thread_root_id),
            author: Author::Agent {
                agent_id: context.session.agent_id,
                session_id: Some(context.session.id),
            },
            kind: "text",
            body: message,
        },
    )
    .await
    .map_err(Refused::Failed)?;
    transcript.entries.push(Entry::Marker {
        id: Uuid::new_v4(),
        at: Utc::now(),
        execution_id: context.execution_id,
        kind: MarkerKind::Published,
    });
    transcript.validate().map_err(|error| {
        Refused::Failed(AppError::Internal(format!("invalid transcript: {error}")))
    })?;
    sqlx::query!(
        r#"UPDATE agent_sessions SET transcript = $3 WHERE id = $1 AND tenant_id = $2"#,
        context.session.id,
        context.tenant_id,
        crate::sessions::document(&transcript).map_err(Refused::Failed)?
    )
    .execute(&mut *tx)
    .await
    .map_err(|error| Refused::Failed(AppError::Database(error)))?;
    tx.commit()
        .await
        .map_err(|error| Refused::Failed(AppError::Database(error)))?;
    Ok(posted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_accepted_and_trimmed() {
        let message = check_arguments(&json!({ "message": "  prod is green  " }))
            .expect("a message that reads well");
        assert_eq!(message, "prod is green");
    }

    #[test]
    fn a_long_message_is_accepted() {
        let long = "a".repeat(10_000);
        let message = check_arguments(&json!({ "message": long })).expect("no size limit");
        assert_eq!(message.chars().count(), 10_000);
    }

    #[test]
    fn what_is_not_a_message_is_refused() {
        for args in [
            json!({}),
            json!({ "message": "   " }),
            json!({ "message": 42 }),
            json!({ "message": "ok", "thread": "another one" }),
            json!([]),
        ] {
            match check_arguments(&args) {
                Ok(message) => panic!("{message} must not pass"),
                Err(refused) => assert!(refused.is_error),
            }
        }
    }
}
