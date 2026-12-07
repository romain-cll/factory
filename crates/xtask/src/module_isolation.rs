use std::{fs, path::Path};

use crate::collect_rs_files;

const FORBIDDEN: &[&str] = &["modules_teams", "modules_enterprise"];

const CORE_CRATES: &[&str] = &["api", "shared", "desktop"];

pub fn run(root: &Path) -> Result<(), usize> {
    let mut total = 0;
    for crate_name in CORE_CRATES {
        let crate_src = root.join("crates").join(crate_name).join("src");
        let mut files = Vec::new();
        collect_rs_files(&crate_src, &mut files);
        for file in &files {
            let is_extension_point = file.components().any(|c| {
                c.as_os_str() == "modules" && file.components().any(|p| p.as_os_str() == "api")
            });
            if is_extension_point {
                continue;
            }
            let Ok(src) = fs::read_to_string(file) else {
                continue;
            };
            for (lineno, line) in src.lines().enumerate() {
                for pattern in FORBIDDEN {
                    if line.contains(pattern) {
                        eprintln!(
                            "{}:{}: reference to `{pattern}` forbidden outside the extension point crates/api/src/modules/",
                            file.display(),
                            lineno + 1
                        );
                        total += 1;
                    }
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
    use super::FORBIDDEN;

    #[test]
    fn detecte_les_references_modules() {
        let line = "use modules_teams::TeamsModule;";
        assert!(FORBIDDEN.iter().any(|p| line.contains(p)));
    }

    #[test]
    fn ignore_le_coeur_propre() {
        let line = "use shared::license::FeatureFlags;";
        assert!(!FORBIDDEN.iter().any(|p| line.contains(p)));
    }
}
