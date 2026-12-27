//! `read_thread`: what was said in the thread the session works in. The scope is
//! the session's own thread, never an identifier the model passes, so a call
//! cannot reach another conversation. Every message is introduced by its author,
//! `from user <@uuid>:` or `from agent <@uuid>:`: the model can mention a person
//! or another agent by copying that id, and no name nor email of a person ever
//! reaches the provider.

use serde_json::{json, Value};

use shared::tool::{truncate_middle, ToolFlags, ToolLocation, ToolResult, ToolSpec};

use super::ToolContext;

pub const NAME: &str = "read_thread";

const DEFAULT_LIMIT: i64 = 30;
const MAX_LIMIT: i64 = 100;
const MAX_BODY: usize = 2_000;

#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME.to_string(),
        description: "Read the messages of the thread you are working in, oldest first. Use it before answering when the earlier part of the conversation matters. Each message is introduced by its author: `from user <@uuid>:` for a person, `from agent <@uuid>:` for an agent. To mention someone in your answer, copy the `<@uuid>` that introduces their messages, never the `<@uuid>` inside a message text: that one names whom the message called.".to_string(),
        location: ToolLocation::Server,
        input_schema: json!({
            "type": "object",
            "properties": {
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_LIMIT,
                    "description": "How many messages to read, the most recent ones."
                }
            },
            "additionalProperties": false
        }),
        flags: ToolFlags::none(),
    }
}

/// `limit` is the only argument, and it must be an integer: anything else is a
/// call the model has to fix, not something to guess.
fn check_arguments(args: &Value) -> Option<ToolResult> {
    let Some(object) = args.as_object() else {
        return Some(ToolResult::error("the arguments must be a JSON object"));
    };
    for key in object.keys() {
        if key != "limit" {
            return Some(ToolResult::error(format!(
                "unknown argument \"{key}\" (only \"limit\" is accepted)"
            )));
        }
    }
    match object.get("limit") {
        None => None,
        Some(value) if value.as_i64().is_some() => None,
        Some(_) => Some(ToolResult::error("\"limit\" must be an integer")),
    }
}

/// The last messages of the session's thread, one line each.
pub async fn run(context: &ToolContext<'_>, args: &Value) -> ToolResult {
    if let Some(refused) = check_arguments(args) {
        return refused;
    }
    let limit = args
        .get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(DEFAULT_LIMIT)
        .clamp(1, MAX_LIMIT);
    let (Some(channel_id), Some(thread_root_id)) =
        (context.session.channel_id, context.session.thread_root_id)
    else {
        return ToolResult::error("this session has no thread to read yet");
    };

    let rows = sqlx::query!(
        r#"SELECT m.id, m.thread_root_id, m.body, m.created_at,
                  m.actor_account_id AS "account?", m.actor_agent_id AS "agent?"
           FROM messages m
           WHERE m.tenant_id = $1 AND m.channel_id = $2
             AND (m.id = $3 OR m.thread_root_id = $3)
           ORDER BY m.created_at DESC
           LIMIT $4"#,
        context.tenant_id,
        channel_id,
        thread_root_id,
        limit
    )
    .fetch_all(&context.state.pool)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, "read_thread failed");
            return ToolResult::error("the thread could not be read");
        }
    };
    if rows.is_empty() {
        return ToolResult::ok("this thread has no message yet");
    }

    let mut lines: Vec<String> = rows
        .iter()
        .rev()
        .map(|row| {
            let author = match (row.account, row.agent) {
                (Some(id), _) => format!("from user <@{id}>"),
                (None, Some(id)) => format!("from agent <@{id}>"),
                (None, None) => "from someone".to_string(),
            };
            let body = truncate_middle(row.body.trim(), MAX_BODY);
            let kind = if row.thread_root_id.is_none() {
                " (thread start)"
            } else {
                ""
            };
            format!(
                "[{}] {author}{kind}: {body}",
                row.created_at.format("%Y-%m-%d %H:%M UTC")
            )
        })
        .collect();
    lines.insert(0, format!("{} message(s):", lines.len()));
    ToolResult::ok(truncate_middle(
        &lines.join("\n"),
        context.tool_output_chars,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_is_the_only_contract_of_the_arguments() {
        assert!(check_arguments(&json!({})).is_none());
        assert!(check_arguments(&json!({ "limit": 5 })).is_none());
    }

    #[test]
    fn an_argument_that_is_not_the_one_expected_is_refused() {
        for args in [
            json!({ "limit": "ten" }),
            json!({ "thread": "another one" }),
            json!([]),
        ] {
            match check_arguments(&args) {
                Some(result) => assert!(result.is_error, "{args} must be refused"),
                None => panic!("{args} must not pass"),
            }
        }
    }
}
