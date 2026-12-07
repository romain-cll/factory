//! Teams module (RBAC, multi-user workspaces, centralized secrets, quotas, audit).
//! Enabled only by a license feature flag. Never referenced from the app core
//! outside the extension point `crates/api/src/modules/` (enforced by the xtask linter).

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
