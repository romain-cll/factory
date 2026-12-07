//! Settings cascade: global → group → agent → workflow → step.
//! The most specific setting (rightmost) wins.

/// Resolves a cascading setting. `levels` is ordered from most general to most
/// specific; returns the first `Some` starting from the right.
#[must_use]
pub fn resolve<T: Clone>(levels: &[Option<T>]) -> Option<T> {
    levels.iter().rev().find_map(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn aucun_reglage_donne_none() {
        let niveaux: [Option<&str>; 5] = [None, None, None, None, None];
        assert_eq!(resolve(&niveaux), None);
    }

    #[test]
    fn le_plus_specifique_gagne() {
        let niveaux = [Some("global"), Some("group"), Some("agent"), None, None];
        assert_eq!(resolve(&niveaux), Some("agent"));
    }

    #[test]
    fn retombe_sur_le_niveau_superieur_si_vide() {
        let niveaux = [Some("global"), None, None, None, Some("step")];
        assert_eq!(resolve(&niveaux), Some("step"));
        let niveaux2 = [Some("global"), None, Some("agent"), None, None];
        assert_eq!(resolve(&niveaux2), Some("agent"));
    }

    #[test]
    fn global_seul_suffit() {
        let niveaux = [Some(42), None, None, None, None];
        assert_eq!(resolve(&niveaux), Some(42));
    }
}
