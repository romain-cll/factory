//! `ask_question`: stop and ask a person. Nothing is executed here - the session
//! keeps the call open in `waiting_user`, and what the person answers becomes its
//! result, which is why the question is a client tool.

use serde_json::{json, Value};

use shared::tool::{ToolFlags, ToolLocation, ToolResult, ToolSpec};

use super::Outcome;

pub const NAME: &str = "ask_question";

const MAX_QUESTION: usize = 2_000;

#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME.to_string(),
        description: "Ask a person a question when you cannot go on without them. It must be the only call of your turn: the session stops and waits for the answer.".to_string(),
        location: ToolLocation::Client,
        input_schema: json!({
            "type": "object",
            "properties": {
                "question": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": MAX_QUESTION,
                    "description": "The question, in one sentence, with the options you see if any."
                }
            },
            "required": ["question"],
            "additionalProperties": false
        }),
        flags: ToolFlags::none(),
    }
}

/// Checks the question, then leaves the call open for a person.
pub fn run(args: &Value) -> Outcome {
    match args.get("question").and_then(Value::as_str).map(str::trim) {
        Some(question) if !question.is_empty() && question.chars().count() <= MAX_QUESTION => {
            Outcome::Waits(question.to_string())
        }
        Some(_) => Outcome::Result(ToolResult::error(format!(
            "the question must be between 1 and {MAX_QUESTION} characters"
        ))),
        None => Outcome::Result(ToolResult::error("the question is missing")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_that_reads_well_waits_for_a_person() {
        assert!(matches!(
            run(&json!({ "question": "prod or staging?" })),
            Outcome::Waits(_)
        ));
    }

    #[test]
    fn an_empty_or_missing_question_is_an_error_result() {
        for args in [
            json!({}),
            json!({ "question": "   " }),
            json!({ "question": 42 }),
        ] {
            match run(&args) {
                Outcome::Result(result) => assert!(result.is_error),
                Outcome::Waits(_) | Outcome::Published(_) => {
                    panic!("{args} must not wait for a person, nor publish")
                }
            }
        }
    }
}
