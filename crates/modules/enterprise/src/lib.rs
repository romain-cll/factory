//! Module entreprise (SSO/SCIM, SLA, vérification de licence Ed25519).
//! La clé privée de signature ne vit jamais ici : seule la clé publique de
//! vérification est embarquée dans le binaire. La paire de clés est générée
//! hors ligne, le jour de la première licence émise.
//! Jamais référencé depuis le cœur hors du point d'extension (linter xtask).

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
    /// Vérifie la signature Ed25519 d'un token de licence contre la clé publique
    /// embarquée. Implémentée quand la première licence est émise (dormant en bêta).
    ///
    /// # Errors
    /// Renvoie `Forbidden` tant que la vérification n'est pas active (bêta).
    pub fn verify_license(_license: &License) -> AppResult<()> {
        Err(AppError::Forbidden(
            "vérification de licence non active en bêta".to_string(),
        ))
    }
}
