//! `list_channels`: the channels the agent is an effective member of (see
//! `crate::membership`), with their id, name and kind — the identifiers a
//! session needs, delivered by a tool result, never read from the prompt.

use serde_json::{json, Value};

use shared::tool::{truncate_middle, ToolFlags, ToolLocation, ToolResult, ToolSpec};

use super::ToolContext;
use crate::membership;

pub const NAME: &str = "list_channels";

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 100;

#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME.to_string(),
        description: "List the channels you are a member of, with their id, name and kind. Direct conversations and the public channels of your categories are included. Use an id with the tool that lists a channel's threads.".to_string(),
        location: ToolLocation::Server,
        input_schema: json!({
            "type": "object",
            "properties": {
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_LIMIT,
                    "description": "How many channels to list."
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

/// The channels the agent is an effective member of, one line each.
pub async fn run(context: &ToolContext<'_>, args: &Value) -> ToolResult {
    if let Some(refused) = check_arguments(args) {
        return refused;
    }
    let limit = args
        .get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(DEFAULT_LIMIT)
        .clamp(1, MAX_LIMIT);
    let mut conn = match context.state.pool.acquire().await {
        Ok(conn) => conn,
        Err(error) => {
            tracing::error!(%error, "list_channels failed");
            return ToolResult::error("the channels could not be listed");
        }
    };
    let channels = match membership::effective_channels_of_agent(
        &mut conn,
        context.tenant_id,
        context.session.agent_id,
        limit,
    )
    .await
    {
        Ok(channels) => channels,
        Err(error) => {
            tracing::error!(%error, "list_channels failed");
            return ToolResult::error("the channels could not be listed");
        }
    };
    if channels.is_empty() {
        return ToolResult::ok("you are not a member of any channel yet");
    }
    let mut lines: Vec<String> = channels
        .iter()
        .map(|channel| {
            let name = channel.name.as_deref().unwrap_or("unnamed");
            format!("{} #{} ({})", channel.id, name, channel.kind)
        })
        .collect();
    lines.insert(0, format!("{} channel(s):", lines.len()));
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
            json!({ "channel": "another one" }),
            json!([]),
        ] {
            match check_arguments(&args) {
                Some(result) => assert!(result.is_error, "{args} must be refused"),
                None => panic!("{args} must not pass"),
            }
        }
    }
}
