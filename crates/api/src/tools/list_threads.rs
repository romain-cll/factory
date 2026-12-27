//! `list_threads`: the thread roots of a channel the agent is an effective
//! member of — id, first line, author, reply count — so the agent can find the
//! conversation it needs. Reading a full thread stays scoped to the session's
//! own thread (`read_thread`); this tool lists roots and first lines only.

use serde_json::{json, Value};
use uuid::Uuid;

use shared::tool::{truncate_middle, ToolFlags, ToolLocation, ToolResult, ToolSpec};

use super::{ToolContext, OUTPUT_CHARS};
use crate::membership;
use crate::sessions::first_line;

pub const NAME: &str = "list_threads";

const DEFAULT_LIMIT: i64 = 30;
const MAX_LIMIT: i64 = 100;
const MAX_FIRST_LINE: usize = 80;

#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME.to_string(),
        description: "List the thread roots of a channel you are a member of: id, first line, author, reply count, the most recent first. Use a root id to know which thread a message belongs to. You read a full thread only in the thread you work in.".to_string(),
        location: ToolLocation::Server,
        input_schema: json!({
            "type": "object",
            "properties": {
                "channel_id": {
                    "type": "string",
                    "description": "The id of the channel, as list_channels returned it."
                },
                "limit": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": MAX_LIMIT,
                    "description": "How many thread roots to list."
                }
            },
            "required": ["channel_id"],
            "additionalProperties": false
        }),
        flags: ToolFlags::none(),
    }
}

/// The arguments as they may be used, or the result that tells the model to fix
/// its call. `channel_id` must be a uuid string, `limit` an integer.
fn check_arguments(args: &Value) -> Result<(Uuid, i64), ToolResult> {
    let Some(object) = args.as_object() else {
        return Err(ToolResult::error("the arguments must be a JSON object"));
    };
    for key in object.keys() {
        if key != "channel_id" && key != "limit" {
            return Err(ToolResult::error(format!(
                "unknown argument \"{key}\" (only \"channel_id\" and \"limit\" are accepted)"
            )));
        }
    }
    let Some(channel_id) = object.get("channel_id").and_then(Value::as_str) else {
        return Err(ToolResult::error("the channel_id is missing"));
    };
    let Ok(channel_id) = Uuid::parse_str(channel_id) else {
        return Err(ToolResult::error("the channel_id must be a uuid"));
    };
    let limit = match object.get("limit") {
        None => DEFAULT_LIMIT,
        Some(value) => match value.as_i64() {
            Some(limit) => limit.clamp(1, MAX_LIMIT),
            None => return Err(ToolResult::error("\"limit\" must be an integer")),
        },
    };
    Ok((channel_id, limit))
}

/// The thread roots of a member channel, most recent first, one line each.
pub async fn run(context: &ToolContext<'_>, args: &Value) -> ToolResult {
    let (channel_id, limit) = match check_arguments(args) {
        Ok(parsed) => parsed,
        Err(refused) => return refused,
    };
    let mut conn = match context.state.pool.acquire().await {
        Ok(conn) => conn,
        Err(error) => {
            tracing::error!(%error, "list_threads failed");
            return ToolResult::error("the threads could not be listed");
        }
    };
    let member = match membership::agent_is_effective_member(
        &mut conn,
        context.tenant_id,
        channel_id,
        context.session.agent_id,
    )
    .await
    {
        Ok(member) => member,
        Err(error) => {
            tracing::error!(%error, "list_threads failed");
            return ToolResult::error("the threads could not be listed");
        }
    };
    if !member {
        return ToolResult::error("you are not a member of this channel");
    }
    let rows = match sqlx::query!(
        r#"SELECT m.id, m.body, m.created_at,
                  m.actor_account_id AS "account?", m.actor_agent_id AS "agent?",
                  (SELECT count(*) FROM messages r
                   WHERE r.tenant_id = m.tenant_id AND r.thread_root_id = m.id) AS "replies!"
           FROM messages m
           WHERE m.tenant_id = $1 AND m.channel_id = $2 AND m.thread_root_id IS NULL
           ORDER BY m.created_at DESC
           LIMIT $3"#,
        context.tenant_id,
        channel_id,
        limit
    )
    .fetch_all(&mut *conn)
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::error!(%error, "list_threads failed");
            return ToolResult::error("the threads could not be listed");
        }
    };
    if rows.is_empty() {
        return ToolResult::ok("this channel has no thread yet");
    }
    let mut lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let author = match (row.account, row.agent) {
                (Some(id), _) => format!("from user <@{id}>"),
                (None, Some(id)) => format!("from agent <@{id}>"),
                (None, None) => "from someone".to_string(),
            };
            format!(
                "[{}] {} {}: {} ({} replies)",
                row.created_at.format("%Y-%m-%d %H:%M UTC"),
                row.id,
                author,
                first_line(&row.body, MAX_FIRST_LINE),
                row.replies
            )
        })
        .collect();
    lines.insert(0, format!("{} thread(s):", lines.len()));
    ToolResult::ok(truncate_middle(&lines.join("\n"), OUTPUT_CHARS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_is_the_only_contract_of_the_arguments() {
        let channel = Uuid::new_v4();
        assert!(check_arguments(&json!({ "channel_id": channel.to_string() })).is_ok());
        assert!(
            check_arguments(&json!({ "channel_id": channel.to_string(), "limit": 5 })).is_ok()
        );
    }

    #[test]
    fn an_argument_that_is_not_the_one_expected_is_refused() {
        let channel = Uuid::new_v4().to_string();
        for args in [
            json!({}),
            json!({ "channel_id": "not-a-uuid" }),
            json!({ "channel_id": channel, "limit": "ten" }),
            json!({ "channel_id": channel, "thread": "another one" }),
            json!([]),
        ] {
            match check_arguments(&args) {
                Ok(parsed) => panic!("{args} must not pass: {parsed:?}"),
                Err(refused) => assert!(refused.is_error, "{args} must be refused"),
            }
        }
    }
}
