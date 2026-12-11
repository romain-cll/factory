//! English-only linter: the project is open source, so every human-readable text
//! (code, comments, docs, error messages, SQL comments, config comments) is English.
//!
//! Detects French-specific characters (accented letters, French guillemets, typographic
//! apostrophe, oe/ae ligatures — written below as unicode escapes so this file stays ASCII)
//! in text files, excluding `docs/reference/` (third-party submodule) and `target/`.
//! Deliberately allowed non-ASCII punctuation: — … → · (used in already-English prose).

use std::{
    fs,
    path::{Path, PathBuf},
};

const FRENCH_CHARS: &[char] = &[
    '\u{00E0}', '\u{00E2}', '\u{00E4}', '\u{00E7}', '\u{00E9}', '\u{00E8}', '\u{00EA}', '\u{00EB}',
    '\u{00EE}', '\u{00EF}', '\u{00F4}', '\u{00F6}', '\u{00F9}', '\u{00FB}', '\u{00FC}', '\u{00C0}',
    '\u{00C2}', '\u{00C4}', '\u{00C7}', '\u{00C9}', '\u{00C8}', '\u{00CA}', '\u{00CB}', '\u{00CC}',
    '\u{00CE}', '\u{00CF}', '\u{00D4}', '\u{00D6}', '\u{00D9}', '\u{00DB}', '\u{00DC}', '\u{00AB}',
    '\u{00BB}', '\u{2019}', '\u{0153}', '\u{00E6}',
];

const TEXT_EXTENSIONS: &[&str] = &["rs", "md", "sql", "toml", "yml", "yaml"];

pub fn run(root: &Path) -> Result<(), usize> {
    let mut files = Vec::new();
    collect_text_files(root, &mut files);

    let mut total = 0;
    for file in &files {
        let Ok(src) = fs::read_to_string(file) else {
            continue;
        };
        for (lineno, msg) in scan(&src) {
            eprintln!("{}:{lineno}: {msg}", file.display());
            total += 1;
        }
    }
    if total == 0 {
        Ok(())
    } else {
        Err(total)
    }
}

fn collect_text_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| {
                n == "target"
                    || n == ".git"
                    || n == ".vibe"
                    || n == "reference"
                    || n == "node_modules"
                    || n == "out"
                    || n == "dist"
            }) {
                continue;
            }
            collect_text_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|e| TEXT_EXTENSIONS.contains(&e.to_string_lossy().as_ref()))
            || path.file_name().is_some_and(|n| n == ".env.example")
        {
            out.push(path);
        }
    }
}

fn scan(src: &str) -> Vec<(usize, String)> {
    let mut findings = Vec::new();
    for (idx, line) in src.lines().enumerate() {
        let lineno = idx + 1;
        for c in line.chars() {
            if FRENCH_CHARS.contains(&c) {
                let excerpt: String = line.chars().take(80).collect();
                findings.push((
                    lineno,
                    format!(
                        "French character '{c}' is forbidden (codebase is English-only): {excerpt}"
                    ),
                ));
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn accepts_english() {
        let src = "/// Doc comment in English.\nfn f() { let s = \"hello world\"; }\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn accepts_neutral_punctuation() {
        let src = "// em dash — ellipsis … arrow → middle dot ·\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn rejects_accented_letters() {
        assert_eq!(scan("let s = \"cl\u{00E9}\";\n").len(), 1);
        assert_eq!(scan("// \u{00E9}t\u{00E9} \u{00E0} Paris\n").len(), 3);
        assert_eq!(scan("\u{00C9}\u{00C8}\u{00CA}\n").len(), 3);
    }

    #[test]
    fn rejects_french_quotes_and_apostrophe() {
        assert_eq!(scan("\"\u{00AB} error \u{00BB}\"\n").len(), 2);
        assert_eq!(scan("\"don't\"\n").len(), 0);
        assert_eq!(scan("l\u{2019}erreur\n").len(), 1);
    }

    #[test]
    fn reports_line_numbers() {
        let src = "ok\nok\nbad \u{00E9} here\n";
        let findings = scan(src);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].0, 3);
    }
}
