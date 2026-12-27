//! `publish`: what the workspace reads. A session is private, so the only way a
//! person learns something is a message in the thread. The destination is never an
//! argument: the session row already carries the thread it belongs to. The message
//! has no size limit - an audit has to fit in it - and concision is asked for, not
//! enforced: one execution says one thing, in one message. The tool keeps its own
//! rules and posts through the shared service (`crate::messages`), so a mention in
//! the message wakes the mentioned agents exactly like a human post does.

use serde_json::{json, Value};
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::tool::{ToolFlags, ToolLocation, ToolResult, ToolSpec};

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

/// Checks the message, then writes it in the thread of the session through the
/// shared posting service. An execution that already spoke is answered with an
/// error result, not a second message.
pub async fn run(context: &ToolContext<'_>, args: &Value) -> Outcome {
    if context.already_published {
        return Outcome::Result(ToolResult::error(
            "this execution already published its message: one execution says one thing, in one message. Do not call this tool again: finish your turn.",
        ));
    }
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
    let posted: AppResult<messages::Posted> = async {
        let mut tx = context
            .state
            .pool
            .begin()
            .await
            .map_err(AppError::Database)?;
        let posted = messages::post(
            &mut tx,
            context.tenant_id,
            NewMessage {
                channel_id,
                thread_root_id: Some(thread_root_id),
                author: Author::Agent {
                    agent_id: context.session.agent_id,
                    session_id: Some(context.session.id),
                },
                kind: "text",
                body: &message,
            },
        )
        .await?;
        tx.commit().await.map_err(AppError::Database)?;
        Ok(posted)
    }
    .await;
    match posted {
        Ok(posted) => {
            messages::announce(context.state, &posted).await;
            Outcome::Published(ToolResult::ok("published"))
        }
        Err(error) => Outcome::Result(ToolResult::error(format!(
            "the message could not be published: {error}"
        ))),
    }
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
