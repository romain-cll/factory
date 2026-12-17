//! `publish`: what the workspace reads. A session is private, so the only way a
//! person learns something is a message in the thread - short, because a thread is
//! a chat, not a report. The destination is never an argument: the session row
//! already carries the thread it belongs to.

use serde_json::{json, Value};

use shared::tool::{ToolFlags, ToolLocation, ToolResult, ToolSpec};

use crate::sessions::publish_message;

use super::{Outcome, ToolContext};

pub const NAME: &str = "publish";

/// What a person reads at once: one or two sentences, three lines at most.
const MAX_MESSAGE: usize = 400;

#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME.to_string(),
        description: "Say something in the thread you work in. One or two sentences a colleague would read: your conclusion, a decision you need, a result somebody was waiting for. Never narrate your work - nobody reads your session - and never repeat what you already published. Call it when you have something essential to say, and always before you finish.".to_string(),
        location: ToolLocation::Server,
        input_schema: json!({
            "type": "object",
            "properties": {
                "message": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": MAX_MESSAGE,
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
    if message.chars().count() > MAX_MESSAGE {
        return Err(ToolResult::error(format!(
            "the message is longer than {MAX_MESSAGE} characters: keep the conclusion, drop the rest"
        )));
    }
    Ok(message.to_string())
}

/// Checks the message, then writes it in the thread of the session.
pub async fn run(context: &ToolContext<'_>, args: &Value) -> Outcome {
    let message = match check_arguments(args) {
        Ok(message) => message,
        Err(refused) => return Outcome::Result(refused),
    };
    match publish_message(context.state, context.tenant_id, context.session, &message).await {
        Ok(_) => Outcome::Published(ToolResult::ok("published")),
        Err(error) => Outcome::Result(ToolResult::error(format!(
            "the message could not be published: {error}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_message_is_accepted_and_trimmed() {
        let message = check_arguments(&json!({ "message": "  prod is green  " }))
            .expect("a message that reads well");
        assert_eq!(message, "prod is green");
    }

    #[test]
    fn what_is_not_one_short_message_is_refused() {
        let long = "a".repeat(MAX_MESSAGE + 1);
        for args in [
            json!({}),
            json!({ "message": "   " }),
            json!({ "message": 42 }),
            json!({ "message": "ok", "thread": "another one" }),
            json!({ "message": long }),
            json!([]),
        ] {
            match check_arguments(&args) {
                Ok(message) => panic!("{message} must not pass"),
                Err(refused) => assert!(refused.is_error),
            }
        }
    }
}
