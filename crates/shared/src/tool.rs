//! Tool contract shared by the agent loop and the desktop client: what a tool
//! declares, where it runs, and how its output is capped before it reaches the
//! provider. Tools are declared in code, in a registry that also takes the tools
//! an MCP server exposes at runtime.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Where a tool runs. `Server` tools execute inside the API; `Client` tools are
/// sent to the desktop, which runs them and answers with the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolLocation {
    Server,
    Client,
}

/// One way a call can be dangerous, like the annotations an MCP server publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RiskFlag {
    /// Cannot be undone (`rm`, `git reset --hard`).
    Irreversible,
    /// Spends money (`pay`, a paid API).
    Paid,
    /// Reaches outside the workspace (`send_email`, a webhook).
    Outbound,
    /// Speaks in the name of a person (`send_message` on their behalf).
    SpeaksAsUser,
}

/// Static risk flags, first filter of the guardian. The decision itself reads
/// the arguments, since `ls` and `rm -rf` are the same tool. A third-party tool
/// without flags is treated as dangerous and always asks for approval.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolFlags(std::collections::BTreeSet<RiskFlag>);

/// The flags serialize as a JSON array of risks, so the schema is an array of
/// `RiskFlag` references, not an object.
impl utoipa::PartialSchema for ToolFlags {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::schema::Array::new(utoipa::openapi::schema::Ref::from_schema_name(
            "RiskFlag",
        ))
        .into()
    }
}

impl ToSchema for ToolFlags {}

impl ToolFlags {
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn new(flags: impl IntoIterator<Item = RiskFlag>) -> Self {
        Self(flags.into_iter().collect())
    }

    #[must_use]
    pub fn contains(&self, risk: RiskFlag) -> bool {
        self.0.contains(&risk)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Declaration of one tool, as the registry holds it and the provider receives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub location: ToolLocation,
    /// JSON schema of the arguments, validated before the call runs.
    #[schema(value_type = Object)]
    pub input_schema: serde_json::Value,
    pub flags: ToolFlags,
}

/// Outcome of one call, as the model reads it. An error is a result like any
/// other: the loop keeps going and the model gets to fix its call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolResult {
    pub content: String,
    pub is_error: bool,
}

impl ToolResult {
    #[must_use]
    pub fn ok(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
        }
    }

    #[must_use]
    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
        }
    }
}

/// Text that replaces the dropped middle of a capped output, with the number of
/// characters left out so the model knows it can page the tool for the rest.
fn truncation_marker(omitted: usize) -> String {
    format!("\n\n[... {omitted} chars truncated ...]\n\n")
}

fn marker_len(omitted: usize) -> usize {
    truncation_marker(omitted).chars().count()
}

/// Caps a tool output at `max_chars`, keeping its head and its tail: a build log
/// ends with the verdict, a listing begins with the path, and both matter more
/// than the middle. Counted in characters, so a multi-byte output is not cut
/// inside a code point. The result never exceeds `max_chars`; below that, the
/// content comes back untouched.
#[must_use]
pub fn truncate_middle(content: &str, max_chars: usize) -> String {
    let total = content.chars().count();
    if total <= max_chars {
        return content.to_string();
    }
    let mut kept = max_chars;
    while kept > 0 && kept + marker_len(total - kept) > max_chars {
        kept -= 1;
    }
    if kept == 0 {
        return content.chars().take(max_chars).collect();
    }
    let head = kept.div_ceil(2);
    let tail = kept - head;
    let mut capped = String::with_capacity(max_chars + 1);
    capped.extend(content.chars().take(head));
    capped.push_str(&truncation_marker(total - kept));
    capped.extend(content.chars().skip(total - tail));
    capped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long_output(head: usize, middle: &str, tail: usize) -> String {
        let mut content = "a".repeat(head);
        content.push_str(middle);
        content.push_str(&"b".repeat(tail));
        content
    }

    #[test]
    fn a_result_is_an_ok_or_an_error() {
        assert!(!ToolResult::ok("done").is_error);
        assert!(ToolResult::error("boom").is_error);
    }

    #[test]
    fn a_location_serializes_in_snake_case() {
        assert_eq!(
            serde_json::to_string(&ToolLocation::Server).unwrap(),
            "\"server\""
        );
        assert_eq!(
            serde_json::to_string(&ToolLocation::Client).unwrap(),
            "\"client\""
        );
    }

    #[test]
    fn flags_read_as_a_set_of_risks() {
        let flags = ToolFlags::new([RiskFlag::Paid, RiskFlag::Outbound]);
        assert!(flags.contains(RiskFlag::Paid));
        assert!(flags.contains(RiskFlag::Outbound));
        assert!(!flags.contains(RiskFlag::Irreversible));
        assert!(!flags.is_empty());
        assert!(ToolFlags::none().is_empty());
        assert_eq!(
            serde_json::to_string(&flags).unwrap(),
            "[\"paid\",\"outbound\"]"
        );
    }

    #[test]
    fn truncate_leaves_a_content_under_the_cap_untouched() {
        assert_eq!(truncate_middle("short", 10), "short");
    }

    #[test]
    fn truncate_leaves_a_content_at_the_cap_untouched() {
        assert_eq!(truncate_middle("0123456789", 10), "0123456789");
    }

    #[test]
    fn truncate_keeps_the_head_and_the_tail_within_the_cap() {
        let content = long_output(1_000, "MIDDLE", 1_000);
        let capped = truncate_middle(&content, 600);
        let length = capped.chars().count();
        assert!(length <= 600, "the cap is a hard limit, got {length}");
        assert!(length > 500, "the cap is used, not thrown away");
        assert!(capped.starts_with("aaaa"));
        assert!(capped.ends_with("bbbb"));
        assert!(!capped.contains("MIDDLE"), "the middle is what goes away");
        assert!(capped.contains("chars truncated"));
    }

    #[test]
    fn truncate_counts_characters_not_bytes() {
        let content = "\u{20ac}".repeat(200);
        let capped = truncate_middle(&content, 120);
        assert!(capped.chars().count() <= 120);
        assert!(capped.starts_with('\u{20ac}'));
        assert!(capped.ends_with('\u{20ac}'));
        assert!(content.len() > capped.len());
    }

    #[test]
    fn truncate_hard_cuts_when_the_cap_cannot_hold_the_marker() {
        assert_eq!(truncate_middle("abcdefghij", 3), "abc");
        assert_eq!(truncate_middle("abc", 0), "");
    }
}
