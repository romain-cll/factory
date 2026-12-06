//! Couche identité abstraite et remplaçable : local en bêta, OIDC/Entra plus tard.
//! L'API ne dépend que de ce trait, jamais d'un provider concret.

use uuid::Uuid;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct AccountIdentity {
    pub account_id: Uuid,
    pub email: String,
    pub name: String,
}

pub trait IdentityProvider: Send + Sync {
    fn authenticate(
        &self,
        token: &str,
    ) -> impl std::future::Future<Output = AppResult<AccountIdentity>> + Send;
}
