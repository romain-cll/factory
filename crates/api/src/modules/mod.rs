//! Point d'extension unique vers les modules commerciaux (teams / enterprise).
//! Seul ce dossier a le droit de référencer `modules_teams` / `modules_enterprise`
//! (règle appliquée par le linter xtask).

use shared::license::{FeatureFlags, LicenseStore};

pub fn feature_flags() -> FeatureFlags {
    LicenseStore::load_from_env().feature_flags()
}

pub fn teams_active() -> bool {
    modules_teams::TeamsModule::new(feature_flags()).is_active()
}

pub fn enterprise_active() -> bool {
    modules_enterprise::EnterpriseModule::new(feature_flags()).is_active()
}
