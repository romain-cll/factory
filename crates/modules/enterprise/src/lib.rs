//! Enterprise module (SSO/SCIM, SLA, Ed25519 license verification).
//! The signing private key never lives here: only the verification public key
//! is embedded in the binary. The key pair is generated offline, on the day
//! the first license is issued.
//! Never referenced from the core outside the extension point (xtask linter).

use shared::error::{AppError, AppResult};
use shared::license::{FeatureFlags, License};

pub struct EnterpriseModule {
    flags: FeatureFlags,
}

impl EnterpriseModule {
    #[must_use]
    pub fn new(flags: FeatureFlags) -> Self {
        Self { flags }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.flags.is_enabled("enterprise")
    }
}

impl EnterpriseModule {
    /// Verifies the Ed25519 signature of a license token against the embedded
    /// public key. Implemented when the first license is issued (dormant in beta).
    ///
    /// # Errors
    /// Returns `Forbidden` while verification is not active (beta).
    pub fn verify_license(_license: &License) -> AppResult<()> {
        Err(AppError::Forbidden(
            "license verification not active in beta".to_string(),
        ))
    }
}
