//! Commercial license and feature flags. The mechanism exists from day 1
//! but stays dormant as long as no license key is issued (everything is free in beta).
//! Ed25519 signature verification lives in `crates/modules/enterprise`;
//! here there are only the types and loading.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseClaims {
    pub plan: String,
    pub features: Vec<String>,
    pub holder: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct License {
    pub token: String,
    pub claims: LicenseClaims,
}

#[derive(Debug, Clone, Default)]
pub struct FeatureFlags {
    features: Vec<String>,
}

impl FeatureFlags {
    #[must_use]
    pub fn from_license(license: Option<&License>) -> Self {
        match license {
            Some(l) => Self {
                features: l.claims.features.clone(),
            },
            None => Self::default(),
        }
    }

    #[must_use]
    pub fn is_enabled(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }
}

pub struct LicenseStore {
    license: Option<License>,
}

impl LicenseStore {
    #[must_use]
    pub fn load_from_env() -> Self {
        let token = std::env::var("FACTORY_LICENSE_KEY").ok();
        let license = token.and_then(|t| decode_unverified(&t));
        Self { license }
    }

    #[must_use]
    pub fn license(&self) -> Option<&License> {
        self.license.as_ref()
    }

    #[must_use]
    pub fn feature_flags(&self) -> FeatureFlags {
        FeatureFlags::from_license(self.license.as_ref())
    }
}

fn decode_unverified(token: &str) -> Option<License> {
    use base64::Engine;
    let claims_b64 = token.split('.').nth(1)?;
    let json = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(claims_b64)
        .ok()?;
    let claims = serde_json::from_slice(&json).ok()?;
    Some(License {
        token: token.to_string(),
        claims,
    })
}
