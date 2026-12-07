//! Single extension point to the commercial modules (teams / enterprise).
//! Only this folder may reference `modules_teams` / `modules_enterprise`
//! (rule enforced by the xtask linter).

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
