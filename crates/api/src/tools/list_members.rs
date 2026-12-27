//! `list_members`: the effective members of the channel the session works in,
//! as mention ids only. A person is named by her mention `<@uuid>`, never by
//! her name or her email, in anything a provider reads — so this tool never
//! returns a name, and its output is safe to send to the provider.

use serde_json::{json, Value};
use uuid::Uuid;

use shared::tool::{truncate_middle, ToolFlags, ToolLocation, ToolResult, ToolSpec};

use super::ToolContext;
use crate::membership;

pub const NAME: &str = "list_members";

#[must_use]
pub fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME.to_string(),
        description: "List the members of the channel you work in, as mentions <@uuid> you can copy into your answers: people first, then agents. Ids only, never names. Takes no argument.".to_string(),
        location: ToolLocation::Server,
        input_schema: json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
        flags: ToolFlags::none(),
    }
}

/// This tool takes no argument: anything else is a call the model has to fix.
fn check_arguments(args: &Value) -> Option<ToolResult> {
    let Some(object) = args.as_object() else {
        return Some(ToolResult::error("the arguments must be a JSON object"));
    };
    if !object.is_empty() {
        return Some(ToolResult::error("this tool takes no argument"));
    }
    None
}

/// The members of the session's channel, ids only, people first then agents,
/// each sorted by id so the output is deterministic.
pub async fn run(context: &ToolContext<'_>, args: &Value) -> ToolResult {
    if let Some(refused) = check_arguments(args) {
        return refused;
    }
    let Some(channel_id) = context.session.channel_id else {
        return ToolResult::error("this session has no channel yet");
    };
    let mut conn = match context.state.pool.acquire().await {
        Ok(conn) => conn,
        Err(error) => {
            tracing::error!(%error, "list_members failed");
            return ToolResult::error("the members could not be listed");
        }
    };
    let members =
        match membership::effective_members_of_channel(&mut conn, context.tenant_id, channel_id)
            .await
        {
            Ok(members) => members,
            Err(error) => {
                tracing::error!(%error, "list_members failed");
                return ToolResult::error("the members could not be listed");
            }
        };
    if members.is_empty() {
        return ToolResult::ok("this channel has no member yet");
    }
    let mut people: Vec<Uuid> = members
        .iter()
        .filter_map(|member| member.account_id)
        .collect();
    let mut agents: Vec<Uuid> = members
        .iter()
        .filter_map(|member| member.agent_id)
        .collect();
    people.sort_unstable();
    agents.sort_unstable();
    let mut lines: Vec<String> = people.iter().map(|id| format!("user <@{id}>")).collect();
    lines.extend(agents.iter().map(|id| format!("agent <@{id}>")));
    lines.insert(0, format!("{} member(s):", lines.len()));
    ToolResult::ok(truncate_middle(
        &lines.join("\n"),
        context.tool_output_chars,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_argument_is_accepted() {
        assert!(check_arguments(&json!({})).is_none());
    }

    #[test]
    fn any_argument_is_refused() {
        for args in [json!({ "channel_id": "x" }), json!([]), json!(null)] {
            match check_arguments(&args) {
                Some(result) => assert!(result.is_error, "{args} must be refused"),
                None => panic!("{args} must not pass"),
            }
        }
    }
}
