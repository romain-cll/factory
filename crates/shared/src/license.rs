//! Licence commerciale et feature flags. La mécanique existe dès le jour 1
//! mais dort tant qu'aucune clé de licence n'est émise (tout est gratuit en bêta).
//! La vérification de signature Ed25519 vit dans `crates/modules/enterprise` ;
//! ici il n'y a que les types et le chargement.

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
