use std::fmt::Write as _;

/// Checks that a commit message follows Conventional Commits: `type(scope): description`.
/// The scope is optional; comment lines (`#`) and the body are ignored.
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
            "header `{first_line}` is not compliant — expected `type(scope): description` (e.g. `feat(api): …`)"
        ));
    };
    if description.trim().is_empty() {
        return Err("empty description after `type(scope):`".to_string());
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
            "unknown type `{ty}` — expected: {}",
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
                "invalid scope `{s}` — lowercase letters/digits and `+ - _ .` only"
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
        assert!(check("feat(api): encrypted secrets").is_ok());
        assert!(check("fix: fixes parsing").is_ok());
        assert!(check("ci: exclude app-design from clippy").is_ok());
        assert!(check("docs(ui.md): rules R1-R9\n\ncommit body\n# comment").is_ok());
    }

    #[test]
    fn rejette_les_non_conformes() {
        assert!(check("AGENTS.md: rule added").is_err());
        assert!(check("feat(api) adds a thing").is_err());
        assert!(check("feature(api): wrong type").is_err());
        assert!(check("feat(): empty scope").is_err());
        assert!(check("feat(api): ").is_err());
        assert!(check("").is_err());
    }
}
