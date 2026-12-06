use std::{fs, path::Path};

use crate::collect_rs_files;

/// Seul ce crate a le droit d'importer `gpui_kit` et d'écrire des literals `px`/`rgb` (thème).
const DESIGN_CRATE: &str = "app-design";

/// xtask est de l'outillage, jamais de l'UI : exclu pour éviter l'auto-détection.
const TOOLING_CRATE: &str = "xtask";

/// R1 : aucun accès direct à gpui-kit / gpui hors du design system.
const FORBIDDEN_IMPORTS: &[&str] = &[
    "gpui_kit",
    "gpui_component",
    "gpui_base",
    "gpui_pre",
    "gpui::",
];

/// R4 : aucune valeur `px`/couleur raw hors du design system (helpers `rem` + `cx.theme()`).
const FORBIDDEN_LITERALS: &[&str] = &["px(", "rgb(", "rgba(", "hsla("];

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
                        "{}:{}: règle R1 : `{pattern}` interdit hors de crates/{DESIGN_CRATE} (passer par app_design)",
                        file.display(),
                        lineno + 1
                    );
                    total += 1;
                }
            }
            for pattern in FORBIDDEN_LITERALS {
                if line.contains(pattern) {
                    eprintln!(
                        "{}:{}: règle R4 : literal `{pattern}` interdit hors de crates/{DESIGN_CRATE} (utiliser cx.theme() ou les helpers rem)",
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
        assert!(FORBIDDEN_LITERALS.iter().any(|p| line.contains(p)));
    }

    #[test]
    fn ignore_le_design_system_et_les_helpers_rem() {
        let line = "use app_design::{div, AppButton};";
        assert!(!FORBIDDEN_IMPORTS.iter().any(|p| line.contains(p)));
        let line = "    .gap_2().text_sm()";
        assert!(!FORBIDDEN_LITERALS.iter().any(|p| line.contains(p)));
    }
}
