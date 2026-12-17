use std::{fs, path::Path};

use crate::collect_rs_files;

/// Every tool the registry declares. The engine must never name one: a tool is a
/// module of `crates/api/src/tools/`, and adding one touches nothing else.
const TOOL_NAMES: &[&str] = &["read_thread", "ask_question", "publish"];

/// Rule: in `crates/api`, a tool name appears only in `src/tools/`. The engine
/// dispatches by the name it receives, so it stays generic and a new tool cannot
/// leak a special case into the loop or the HTTP layer.
pub fn run(root: &Path) -> Result<(), usize> {
    let api_src = root.join("crates").join("api").join("src");
    let mut files = Vec::new();
    collect_rs_files(&api_src, &mut files);
    let tools_dir = api_src.join("tools");
    let mut total = 0;
    for file in &files {
        if file.starts_with(&tools_dir) {
            continue;
        }
        let Ok(src) = fs::read_to_string(file) else {
            continue;
        };
        for (lineno, line) in src.lines().enumerate() {
            let Some(name) = TOOL_NAMES.iter().find(|name| names_tool(line, name)) else {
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

/// Matches the tool name as a quoted string literal, so `read_thread::NAME` in
/// the tools module and a word in a sentence stay legal.
fn names_tool(line: &str, name: &str) -> bool {
    line.contains(&format!("\"{name}\""))
}

#[cfg(test)]
mod tests {
    #[test]
    fn detecte_un_nom_d_outil() {
        let line = r#"if call.name == "ask_question" {"#;
        assert!(super::names_tool(line, "ask_question"));
    }

    #[test]
    fn detecte_un_nom_d_outil_dans_un_message() {
        let line = r#"format!("unknown tool {name} (read_thread is one)")"#;
        assert!(!super::names_tool(line, "read_thread"), "not a literal");
        let literal = r#"tool_name("read_thread")"#;
        assert!(super::names_tool(literal, "read_thread"));
    }

    #[test]
    fn ignore_le_coeur_propre() {
        let line = "let name = tool_call.name;";
        assert!(!super::TOOL_NAMES
            .iter()
            .any(|name| super::names_tool(line, name)));
    }
}
