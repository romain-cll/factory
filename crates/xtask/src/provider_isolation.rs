use std::{fs, path::Path};

use crate::collect_rs_files;

/// Known LLM provider domains: no direct calls outside the gateway.
const PROVIDER_DOMAINS: &[&str] = &[
    "api.mistral.ai",
    "api.openai.com",
    "api.anthropic.com",
    "generativelanguage.googleapis.com",
    "api.resend.com",
];

/// Only these directories of `crates/api/src` may hold an outgoing HTTP client
/// (the provider gateway, and Resend email sending).
const HTTP_ALLOWED_DIRS: &[&str] = &["models", "auth"];

/// Rule: in `crates/api`, any HTTP call to a provider (or any use of `reqwest`)
/// is forbidden outside `src/models/` (gateway) and `src/auth/` (Resend).
/// A provider is only ever called through the `ModelProvider` trait.
pub fn run(root: &Path) -> Result<(), usize> {
    let api_src = root.join("crates").join("api").join("src");
    let mut files = Vec::new();
    collect_rs_files(&api_src, &mut files);
    let mut total = 0;
    for file in &files {
        let rel = file.strip_prefix(&api_src).unwrap_or(file);
        let top_dir = rel.components().next().and_then(|c| c.as_os_str().to_str());
        let http_allowed = top_dir.is_some_and(|d| HTTP_ALLOWED_DIRS.contains(&d));
        let Ok(src) = fs::read_to_string(file) else {
            continue;
        };
        for (lineno, line) in src.lines().enumerate() {
            if !http_allowed && PROVIDER_DOMAINS.iter().any(|d| line.contains(d)) {
                eprintln!(
                    "{}:{}: provider domain `{}` forbidden outside crates/api/src/models/ and src/auth/",
                    file.display(),
                    lineno + 1,
                    PROVIDER_DOMAINS
                        .iter()
                        .find(|d| line.contains(**d))
                        .unwrap_or(&"?")
                );
                total += 1;
            }
            if !http_allowed && line.contains("reqwest::") {
                eprintln!(
                    "{}:{}: `reqwest` forbidden outside crates/api/src/models/ and src/auth/ (go through the gateway)",
                    file.display(),
                    lineno + 1
                );
                total += 1;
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
    #[test]
    fn detecte_un_domaine_provider() {
        let line = r#"const URL: &str = "https://api.mistral.ai/v1/chat/completions";"#;
        assert!(super::PROVIDER_DOMAINS.iter().any(|d| line.contains(d)));
    }

    #[test]
    fn detecte_reqwest_hors_gateway() {
        let line = "let client = reqwest::Client::new();";
        assert!(line.contains("reqwest::"));
    }

    #[test]
    fn ignore_le_coeur_propre() {
        let line = "use shared::model::ChatRequest;";
        assert!(!super::PROVIDER_DOMAINS.iter().any(|d| line.contains(d)));
        assert!(!line.contains("reqwest::"));
    }
}
