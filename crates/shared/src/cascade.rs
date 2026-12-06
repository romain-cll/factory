//! Cascade de réglages : global → groupe → agent → workflow → étape.
//! Le réglage le plus précis (le plus à droite) l'emporte.

/// Résout un réglage en cascade. `levels` est ordonné du plus général au plus
/// spécifique ; retourne le premier `Some` en partant de la droite.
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
        let niveaux = [Some("global"), Some("groupe"), Some("agent"), None, None];
        assert_eq!(resolve(&niveaux), Some("agent"));
    }

    #[test]
    fn retombe_sur_le_niveau_superieur_si_vide() {
        let niveaux = [Some("global"), None, None, None, Some("étape")];
        assert_eq!(resolve(&niveaux), Some("étape"));
        let niveaux2 = [Some("global"), None, Some("agent"), None, None];
        assert_eq!(resolve(&niveaux2), Some("agent"));
    }

    #[test]
    fn global_seul_suffit() {
        let niveaux = [Some(42), None, None, None, None];
        assert_eq!(resolve(&niveaux), Some(42));
    }
}
