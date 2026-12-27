use std::{fs, path::Path};

use crate::collect_rs_files;

/// Rule: in `crates/api`, a tool name appears only in `src/tools/`. The engine
/// dispatches by the name it receives, so it stays generic and a new tool cannot
/// leak a special case into the loop or the HTTP layer. The forbidden names are
/// derived from the registry itself — every `pub const NAME` of `src/tools/` —
/// so adding a tool touches nothing else.
pub fn run(root: &Path) -> Result<(), usize> {
    let api_src = root.join("crates").join("api").join("src");
    let tools_dir = api_src.join("tools");
    let names = tool_names(&tools_dir);
    if names.is_empty() {
        eprintln!(
            "{}: no tool declaration found (pub const NAME) — the registry must declare its tools",
            tools_dir.display()
        );
        return Err(1);
    }
    let mut files = Vec::new();
    collect_rs_files(&api_src, &mut files);
    let mut total = 0;
    for file in &files {
        if file.starts_with(&tools_dir) {
            continue;
        }
        let Ok(src) = fs::read_to_string(file) else {
            continue;
        };
        for (lineno, line) in src.lines().enumerate() {
            let Some(name) = names.iter().find(|name| names_tool(line, name)) else {
                continue;
            };
            eprintln!(
                "{}:{}: tool name `{name}` forbidden outside crates/api/src/tools/ (the engine dispatches, it never names a tool)",
                file.display(),
                lineno + 1
            );
            total += 1;
        }
    }
    if total == 0 {
        Ok(())
    } else {
        Err(total)
    }
}

/// The tool names the registry declares: every `pub const NAME: &str = "..."` of
/// the tools modules, sorted and deduplicated.
fn tool_names(tools_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_rs_files(tools_dir, &mut files);
    let mut names = Vec::new();
    for file in files {
        let Ok(src) = fs::read_to_string(&file) else {
            continue;
        };
        names.extend(extract_names(&src));
    }
    names.sort_unstable();
    names.dedup();
    names
}

/// The names declared in one tools module source.
fn extract_names(src: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in src.lines() {
        let Some(rest) = line.trim_start().strip_prefix("pub const NAME: &str = \"") else {
            continue;
        };
        let Some(end) = rest.find('"') else {
            continue;
        };
        names.push(rest[..end].to_string());
    }
    names
}

/// Matches the tool name as a quoted string literal, so `read_thread::NAME` in
/// the tools module and a word in a sentence stay legal.
fn names_tool(line: &str, name: &str) -> bool {
    line.contains(&format!("\"{name}\""))
}

#[cfg(test)]
mod tests {
    #[test]
    fn extracts_the_declared_names() {
        let src = "pub const NAME: &str = \"read_thread\";\n\npub const OUTPUT_CHARS: usize = 20_000;\n    pub const NAME: &str = \"publish\";\n";
        assert_eq!(super::extract_names(src), ["read_thread", "publish"]);
    }

    #[test]
    fn ignores_declarations_that_are_not_tool_names() {
        let src = "pub const MAX: usize = 3;\nconst NAME: &str = \"nope\";\npub const NAME: &str = unquoted;\n";
        assert_eq!(super::extract_names(src), Vec::<String>::new());
    }

    #[test]
    fn detects_a_tool_name_literal() {
        let line = r#"if call.name == "ask_question" {"#;
        assert!(super::names_tool(line, "ask_question"));
    }

    #[test]
    fn detects_a_tool_name_literal_in_a_message() {
        let line = r#"format!("unknown tool {name} (read_thread is one)")"#;
        assert!(!super::names_tool(line, "read_thread"), "not a literal");
        let literal = r#"tool_name("read_thread")"#;
        assert!(super::names_tool(literal, "read_thread"));
    }

    #[test]
    fn ignores_a_plain_variable() {
        let line = "let name = tool_call.name;";
        assert!(!super::names_tool(line, "read_thread"));
    }
}
