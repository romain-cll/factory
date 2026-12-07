use std::{fs, path::Path};

use crate::collect_rs_files;

/// Only this crate may import `gpui_kit` and write raw `px`/`rgb` literals (theme).
const DESIGN_CRATE: &str = "app-design";

/// xtask is tooling, never UI: excluded to avoid self-detection.
const TOOLING_CRATE: &str = "xtask";

/// R1: no direct access to gpui-kit / gpui outside the design system.
const FORBIDDEN_IMPORTS: &[&str] = &[
    "gpui_kit",
    "gpui_component",
    "gpui_base",
    "gpui_pre",
    "gpui::",
];

/// R4: no raw `px`/color literals outside the design system (`rem` helpers + `cx.theme()`).
/// Only numeric literals are forbidden; `px(variable)` (a token passed through) is fine.
const FORBIDDEN_LITERALS: &[&str] = &["px(", "rgb(", "rgba(", "hsla("];

fn is_numeric_literal_after(line: &str, pattern: &str) -> bool {
    let Some(pos) = line.find(pattern) else {
        return false;
    };
    let rest = line[pos + pattern.len()..].trim_start();
    rest.chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '.')
}

pub fn run(root: &Path) -> Result<(), usize> {
    let mut files = Vec::new();
    collect_rs_files(&root.join("crates"), &mut files);
    let mut total = 0;
    for file in &files {
        let skip = file.components().any(|c| {
            let name = c.as_os_str();
            name == DESIGN_CRATE || name == TOOLING_CRATE
        });
        if skip {
            continue;
        }
        let Ok(src) = fs::read_to_string(file) else {
            continue;
        };
        for (lineno, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for pattern in FORBIDDEN_IMPORTS {
                if line.contains(pattern) {
                    eprintln!(
                        "{}:{}: rule R1: `{pattern}` forbidden outside crates/{DESIGN_CRATE} (go through app_design)",
                        file.display(),
                        lineno + 1
                    );
                    total += 1;
                }
            }
            for pattern in FORBIDDEN_LITERALS {
                if is_numeric_literal_after(line, pattern) {
                    eprintln!(
                        "{}:{}: rule R4: literal `{pattern}` forbidden outside crates/{DESIGN_CRATE} (use cx.theme() or the rem helpers)",
                        file.display(),
                        lineno + 1
                    );
                    total += 1;
                }
            }
        }
    }
    if total == 0 {
        Ok(())
    } else {
        Err(total)
    }
}

#[cfg(test)]
mod tests {
    use super::{FORBIDDEN_IMPORTS, FORBIDDEN_LITERALS};

    #[test]
    fn detecte_un_import_gpui_kit() {
        let line = "use gpui_kit::div;";
        assert!(FORBIDDEN_IMPORTS.iter().any(|p| line.contains(p)));
    }

    #[test]
    fn detecte_un_literal_px() {
        let line = "    .w(px(340.0))";
        assert!(FORBIDDEN_LITERALS
            .iter()
            .any(|p| super::is_numeric_literal_after(line, p)));
    }

    #[test]
    fn autorise_px_avec_une_variable() {
        let line = "    .px(t.space_7)";
        assert!(!FORBIDDEN_LITERALS
            .iter()
            .any(|p| super::is_numeric_literal_after(line, p)));
    }

    #[test]
    fn ignore_le_design_system_et_les_helpers_rem() {
        let line = "use app_design::{div, AppButton};";
        assert!(!FORBIDDEN_IMPORTS.iter().any(|p| line.contains(p)));
        let line = "    .gap_2().text_sm()";
        assert!(!FORBIDDEN_LITERALS.iter().any(|p| line.contains(p)));
    }
}
