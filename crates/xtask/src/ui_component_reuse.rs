use std::{fs, path::Path};

use crate::collect_rs_files;

/// Screens are the only place where hand-rolled interaction state is rejected.
const SCREENS_DIR: &str = "crates/desktop/src/screens";

/// Field declarations that hand-roll an open/visible state inside a screen.
const OPEN_STATE_FIELDS: &[&str] = &["open: bool", "is_open: bool", "visible: bool"];

/// Mouse handlers typically wired to such a hand-rolled state.
const MOUSE_HANDLERS: &[&str] = &["on_mouse_down(", "on_click("];

fn is_open_state_field(line: &str) -> bool {
    let trimmed = line.trim_start();
    OPEN_STATE_FIELDS.iter().any(|p| trimmed.contains(p))
        || (trimmed.contains("show_") && trimmed.contains(": bool"))
}

/// Returns the 1-based line numbers of the mouse handlers that look wired to a
/// hand-rolled open/close state in the same source file.
pub fn check_source(src: &str) -> Vec<usize> {
    if !src.lines().any(is_open_state_field) {
        return Vec::new();
    }
    src.lines()
        .enumerate()
        .filter(|(_, line)| MOUSE_HANDLERS.iter().any(|h| line.contains(h)))
        .map(|(i, _)| i + 1)
        .collect()
}

pub fn run(root: &Path) -> Result<(), usize> {
    let mut files = Vec::new();
    collect_rs_files(&root.join(SCREENS_DIR), &mut files);
    let mut total = 0;
    for file in &files {
        let Ok(src) = fs::read_to_string(file) else {
            continue;
        };
        for lineno in check_source(&src) {
            eprintln!(
                "{}:{}: rule ui_component_reuse: manual open/close state + mouse handler in a screen — browse the gpui-kit component catalog (https://gpui-kit.com/component/) and reuse the matching component via app_design first",
                file.display(),
                lineno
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

#[cfg(test)]
mod tests {
    use super::{check_source, run};

    #[test]
    fn detecte_un_etat_ouvert_manuel_avec_handler() {
        let src = "struct S {\n    is_open: bool,\n}\nimpl S {\n    fn r(&self) {\n        div().on_mouse_down(|_, _, _| {})\n    }\n}\n";
        let hits = check_source(src);
        assert_eq!(hits, vec![6]);
    }

    #[test]
    fn detecte_un_prefixe_show_avec_handler() {
        let src =
            "struct S {\n    show_menu: bool,\n}\nfn r() {\n    div().on_click(|_, _, _| {})\n}\n";
        let hits = check_source(src);
        assert_eq!(hits, vec![5]);
    }

    #[test]
    fn autorise_un_click_sans_etat_ouvert() {
        let src = "fn r() {\n    div().on_click(|_, _, _| {})\n}\n";
        assert_eq!(check_source(src), Vec::<usize>::new());
    }

    #[test]
    fn autorise_un_etat_ouvert_sans_handler_souris() {
        let src = "struct S {\n    open: bool,\n}\n";
        assert_eq!(check_source(src), Vec::<usize>::new());
    }

    #[test]
    fn les_screens_actuels_ne_reimplementent_pas_d_overlay() {
        assert!(run(&crate::workspace_root()).is_ok());
    }
}
