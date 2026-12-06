use std::fmt::Write as _;

/// Vérifie qu'un message de commit suit Conventional Commits : `type(scope): description`.
/// Le scope est optionnel ; les lignes de commentaire (`#`) et le corps sont ignorés.
const TYPES: &[&str] = &[
    "feat", "fix", "docs", "ci", "chore", "refactor", "test", "perf", "build", "style", "revert",
];

pub fn check(message: &str) -> Result<(), String> {
    let first_line = message
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("");

    let Some((head, description)) = first_line.split_once(": ") else {
        return Err(format!(
            "en-tête `{first_line}` non conforme — attendu `type(scope): description` (ex. `feat(api): …`)"
        ));
    };
    if description.trim().is_empty() {
        return Err("description vide après `type(scope):`".to_string());
    }

    let (ty, scope) = match head.split_once('(') {
        Some((t, rest)) => {
            let scope = rest.strip_suffix(')').unwrap_or(rest);
            (t, Some(scope))
        }
        None => (head, None),
    };
    if !TYPES.contains(&ty) {
        let mut liste = String::new();
        for t in TYPES {
            let _ = write!(liste, "{t} ");
        }
        return Err(format!(
            "type `{ty}` inconnu — attendu : {}",
            liste.trim_end()
        ));
    }
    if let Some(s) = scope {
        let valide = !s.is_empty()
            && s.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '-' | '_' | '.')
            });
        if !valide {
            return Err(format!(
                "scope `{s}` invalide — minuscules/chiffres et `+ - _ .` uniquement"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn accepte_conventional_commits() {
        assert!(check("feat(api): secrets chiffrés").is_ok());
        assert!(check("fix: corrige le parsing").is_ok());
        assert!(check("ci: exclure app-design du clippy").is_ok());
        assert!(check("docs(ui.md): règles R1-R9\n\ncorps du commit\n# commentaire").is_ok());
    }

    #[test]
    fn rejette_les_non_conformes() {
        assert!(check("AGENTS.md: règle ajoutée").is_err());
        assert!(check("feat(api) ajoute un truc").is_err());
        assert!(check("feature(api): faute de type").is_err());
        assert!(check("feat(): scope vide").is_err());
        assert!(check("feat(api): ").is_err());
        assert!(check("").is_err());
    }
}
