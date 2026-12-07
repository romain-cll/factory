//! UI strings linter: display strings in desktop screens (`crates/desktop/src/screens/`)
//! must come from the i18n layer (`text::*`). A literal is treated as a sentence when it
//! contains a space AND a word of 2+ lowercase letters; technical strings (ids, date
//! formats like "%d/%m %H:%M", join separators) are allowed.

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
    let screens = root.join("crates/desktop/src/screens");
    let mut files = Vec::new();
    if screens.is_dir() {
        collect_rs_files(&screens, &mut files);
    }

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

/// A literal is a sentence if it has a space and a lowercase word of 2+ letters.
fn is_sentence(content: &[char]) -> bool {
    let s: String = content.iter().collect();
    if !s.contains(' ') {
        return false;
    }
    let mut run = 0u32;
    for c in s.chars() {
        if c.is_ascii_lowercase() {
            run += 1;
            if run >= 2 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

struct Scanner {
    chars: Vec<char>,
    i: usize,
    line: usize,
    state: State,
    str_start_line: usize,
    str_content: Vec<char>,
    findings: Vec<(usize, String)>,
}

impl Scanner {
    fn new(src: &str) -> Self {
        Self {
            chars: src.chars().collect(),
            i: 0,
            line: 1,
            state: State::Normal,
            str_start_line: 0,
            str_content: Vec::new(),
            findings: Vec::new(),
        }
    }

    fn flush_string(&mut self) {
        let content: String = self.str_content.iter().collect();
        for pat in ["{e}", "{err}", "{error}"] {
            if content.contains(pat) {
                let excerpt: String = self.str_content.iter().take(60).collect();
                self.findings.push((
                    self.str_start_line,
                    format!(
                        "raw error formatting {pat} is forbidden in screens (show i18n text via text::*, log the detail): \"{excerpt}…\""
                    ),
                ));
                return;
            }
        }
        if is_sentence(&self.str_content) {
            let excerpt: String = self.str_content.iter().take(60).collect();
            self.findings.push((
                self.str_start_line,
                format!(
                    "display string with a space is forbidden in screens (use text::*): \"{excerpt}…\""
                ),
            ));
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.i + ahead).copied()
    }

    fn start_string(&mut self, hashes: usize) {
        self.state = if hashes == 0 {
            State::Str
        } else {
            State::RawStr(hashes)
        };
        self.str_start_line = self.line;
        self.str_content.clear();
    }

    fn scan(mut self) -> Vec<(usize, String)> {
        while self.i < self.chars.len() {
            let c = self.chars[self.i];
            if c == '\n' {
                self.line += 1;
                if self.state == State::LineComment {
                    self.state = State::Normal;
                }
                self.i += 1;
                continue;
            }
            match self.state {
                State::Normal => self.step_normal(c),
                State::LineComment => self.i += 1,
                State::BlockComment => self.step_block_comment(c),
                State::Str => self.step_str(c),
                State::RawStr(hashes) => self.step_raw_str(c, hashes),
                State::Char => self.step_char(c),
            }
        }
        self.findings
    }

    fn step_normal(&mut self, c: char) {
        if c == '/' && self.peek(1) == Some('/') {
            self.state = State::LineComment;
            self.i += 2;
            return;
        }
        if c == '/' && self.peek(1) == Some('*') {
            self.state = State::BlockComment;
            self.i += 2;
            return;
        }
        if c == '"' {
            self.start_string(0);
            self.i += 1;
            return;
        }
        if c == 'r' && matches!(self.peek(1), Some('"' | '#')) {
            let mut j = self.i + 1;
            let mut hashes = 0;
            while self.peek_at(j) == Some('#') {
                hashes += 1;
                j += 1;
            }
            if self.peek_at(j) == Some('"') {
                self.start_string(hashes);
                self.i = j + 1;
                return;
            }
        }
        if c == '\'' {
            let simple = self.peek_at(self.i + 2) == Some('\'');
            let escaped = self.peek(1) == Some('\\') && self.peek_at(self.i + 3) == Some('\'');
            if simple || escaped {
                self.state = State::Char;
            }
            self.i += 1;
            return;
        }
        self.i += 1;
    }

    fn peek_at(&self, idx: usize) -> Option<char> {
        self.chars.get(idx).copied()
    }

    fn step_block_comment(&mut self, c: char) {
        if c == '*' && self.peek(1) == Some('/') {
            self.state = State::Normal;
            self.i += 2;
            return;
        }
        self.i += 1;
    }

    fn step_str(&mut self, c: char) {
        if c == '\\' {
            if let Some(next) = self.peek(1) {
                self.str_content.push(next);
            }
            self.i += 2;
            return;
        }
        if c == '"' {
            self.flush_string();
            self.state = State::Normal;
        }
        self.str_content.push(c);
        self.i += 1;
    }

    fn step_raw_str(&mut self, c: char, hashes: usize) {
        if c == '"' {
            let mut found = 0;
            let mut k = self.i + 1;
            while found < hashes && self.peek_at(k) == Some('#') {
                found += 1;
                k += 1;
            }
            if found == hashes {
                self.flush_string();
                self.state = State::Normal;
                self.i = k;
                return;
            }
        }
        self.str_content.push(c);
        self.i += 1;
    }

    fn step_char(&mut self, c: char) {
        if c == '\\' {
            self.i += 2;
            return;
        }
        if c == '\'' {
            self.state = State::Normal;
        }
        self.i += 1;
    }
}

fn scan(src: &str) -> Vec<(usize, String)> {
    Scanner::new(src).scan()
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn accepts_ids_single_words_and_formats() {
        let src = "let id = \"send-code\";\nlet label = \"Save\";\nlet f = \"%d/%m/%Y %H:%M\";\nlet j = \", \";\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn rejects_sentences() {
        let src = "AppButton::new(\"save\", \"Save key\")\n";
        assert_eq!(scan(src).len(), 1);
        assert_eq!(scan("let s = \"task interrupted: {e}\";\n").len(), 1);
    }

    #[test]
    fn ignores_comments_and_format_args() {
        let src = "// Save the key here\nlet s = format!(\"{name}\");\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn ignores_char_literal_space() {
        let src = "let c = ' ';\nlet s = \"ok\";\n";
        assert_eq!(scan(src), Vec::new());
    }

    #[test]
    fn rejects_raw_error_formatting() {
        assert_eq!(scan("let s = format!(\"Error: {e}\");\n").len(), 1);
        assert_eq!(scan("let s = format!(\"{err}\");\n").len(), 1);
        assert_eq!(scan("let s = \"{name}\";\n").len(), 0);
    }

    #[test]
    fn raw_strings_are_scanned_too() {
        let src = "let s = r#\"Save key\"#;\n";
        assert_eq!(scan(src).len(), 1);
    }
}
