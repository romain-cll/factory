//! Settings cascade: workspace → channel → agent → workflow → step.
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
    fn no_setting_gives_none() {
        let levels: [Option<&str>; 5] = [None, None, None, None, None];
        assert_eq!(resolve(&levels), None);
    }

    #[test]
    fn most_specific_wins() {
        let levels = [
            Some("workspace"),
            Some("channel"),
            Some("agent"),
            None,
            None,
        ];
        assert_eq!(resolve(&levels), Some("agent"));
    }

    #[test]
    fn falls_back_to_upper_level_when_empty() {
        let levels = [Some("workspace"), None, None, None, Some("step")];
        assert_eq!(resolve(&levels), Some("step"));
        let levels2 = [Some("workspace"), None, Some("agent"), None, None];
        assert_eq!(resolve(&levels2), Some("agent"));
    }

    #[test]
    fn workspace_alone_is_enough() {
        let levels = [Some(42), None, None, None, None];
        assert_eq!(resolve(&levels), Some(42));
    }
}
