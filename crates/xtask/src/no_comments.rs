use std::{fs, path::Path};

use crate::collect_rs_files;

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Normal,
    LineComment,
    BlockComment,
    Str,
    RawStr(usize),
    Char,
}

pub fn run(root: &Path) -> Result<(), usize> {
    let mut files = Vec::new();
    collect_rs_files(root, &mut files);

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

fn scan(src: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = src.chars().collect();
    let mut findings = Vec::new();
    let mut state = State::Normal;
    let mut i = 0;
    let mut line = 1usize;

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            if state == State::LineComment {
                state = State::Normal;
            }
            i += 1;
            continue;
        }

        match state {
            State::Normal => {
                if c == '/' && chars.get(i + 1) == Some(&'/') {
                    if matches!(chars.get(i + 2), Some('/' | '!')) {
                        state = State::LineComment;
                        i += 3;
                        continue;
                    }
                    findings.push((
                        line,
                        "commentaire `//` interdit (doc autorisée : /// ou //!)".to_string(),
                    ));
                    state = State::LineComment;
                    i += 2;
                    continue;
                }
                if c == '/' && chars.get(i + 1) == Some(&'*') {
                    if matches!(chars.get(i + 2), Some('*' | '!')) {
                        state = State::BlockComment;
                        i += 3;
                        continue;
                    }
                    findings.push((
                        line,
                        "commentaire bloc `/* */` interdit (doc autorisée : /** ou /*!)"
                            .to_string(),
                    ));
                    state = State::BlockComment;
                    i += 2;
                    continue;
                }
                if c == '"' {
                    state = State::Str;
                    i += 1;
                    continue;
                }
                if c == 'r' && i + 1 < chars.len() && (chars[i + 1] == '"' || chars[i + 1] == '#') {
                    let mut j = i + 1;
                    let mut hashes = 0;
                    while j < chars.len() && chars[j] == '#' {
                        hashes += 1;
                        j += 1;
                    }
                    if j < chars.len() && chars[j] == '"' {
                        state = State::RawStr(hashes);
                        i = j + 1;
                        continue;
                    }
                }
                if c == '\'' {
                    let simple_char = i + 2 < chars.len() && chars[i + 2] == '\'';
                    let escaped_char =
                        i + 3 < chars.len() && chars[i + 1] == '\\' && chars[i + 3] == '\'';
                    if simple_char || escaped_char {
                        state = State::Char;
                    }
                    i += 1;
                    continue;
                }
                if c == '#' && chars.get(i + 1) == Some(&'[') {
                    let rest: String = chars[i..(i + 12).min(chars.len())].iter().collect();
                    if rest.starts_with("#[allow(") {
                        findings.push((
                            line,
                            "`#[allow(...)]` interdit : corriger la cause, pas le symptôme"
                                .to_string(),
                        ));
                    }
                }
                i += 1;
            }
            State::LineComment => {
                i += 1;
            }
            State::BlockComment => {
                if c == '*' && chars.get(i + 1) == Some(&'/') {
                    state = State::Normal;
                    i += 2;
                    continue;
                }
                i += 1;
            }
            State::Str => {
                if c == '\\' {
                    i += 2;
                    continue;
                }
                if c == '"' {
                    state = State::Normal;
                }
                i += 1;
            }
            State::RawStr(hashes) => {
                if c == '"' {
                    let mut k = i + 1;
                    let mut found = 0;
                    while k < chars.len() && chars[k] == '#' && found < hashes {
                        found += 1;
                        k += 1;
                    }
                    if found == hashes {
                        state = State::Normal;
                        i = k;
                        continue;
                    }
                }
                i += 1;
            }
            State::Char => {
                if c == '\\' {
                    i += 2;
                    continue;
                }
                if c == '\'' {
                    state = State::Normal;
                }
                i += 1;
            }
        }
    }

    findings
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn autorise_les_doc_comments() {
        let src = "/// doc\n//! doc module\nfn f() {}\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn interdit_les_commentaires_inline() {
        let src = "fn f() {\n    // ceci est interdit\n    let x = 1;\n}\n";
        assert_eq!(scan(src).len(), 1);
    }

    #[test]
    fn ignore_les_slashes_dans_les_strings() {
        let src = "fn f() {\n    let url = \"http://127.0.0.1:8080\";\n}\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn ignore_les_raw_strings() {
        let src = "let q = r#\"SELECT \"//\" FROM t\"#;\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn interdit_les_allow() {
        let src = "#[allow(dead_code)]\nfn f() {}\n";
        assert_eq!(scan(src).len(), 1);
    }
}
