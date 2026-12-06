//! Module équipes (RBAC, workspaces multi-utilisateurs, secrets centralisés, quotas, audit).
//! Activé uniquement par feature flag de licence. Jamais référencé depuis le cœur
//! de l'app hors du point d'extension `crates/api/src/modules/` (appliqué par le linter xtask).

use shared::license::FeatureFlags;

pub struct TeamsModule {
    flags: FeatureFlags,
}

impl TeamsModule {
    #[must_use]
    pub fn new(flags: FeatureFlags) -> Self {
        Self { flags }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.flags.is_enabled("teams")
    }
}
