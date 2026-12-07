use std::{fs, path::Path};

use crate::collect_rs_files;

/// Domaines des providers LLM connus : aucun appel direct hors de la gateway.
const PROVIDER_DOMAINS: &[&str] = &[
    "api.mistral.ai",
    "api.openai.com",
    "api.anthropic.com",
    "generativelanguage.googleapis.com",
    "api.resend.com",
];

/// Seuls ces répertoires de `crates/api/src` peuvent tenir un client HTTP sortant
/// (la gateway des providers, et l'envoi d'email Resend).
const HTTP_ALLOWED_DIRS: &[&str] = &["models", "auth"];

/// Règle : dans `crates/api`, tout appel HTTP vers un provider (ou tout usage de
/// `reqwest`) est interdit hors de `src/models/` (gateway) et `src/auth/`
/// (Resend). Un provider ne s'appelle que via le trait `ModelProvider`.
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
                    "{}:{}: domaine provider `{}` interdit hors de crates/api/src/models/ et src/auth/",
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
                    "{}:{}: `reqwest` interdit hors de crates/api/src/models/ et src/auth/ (passe par la gateway)",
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
