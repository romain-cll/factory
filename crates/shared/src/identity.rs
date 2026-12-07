//! Abstract, replaceable identity layer: local in beta, OIDC/Entra later.
//! The API depends only on this trait, never on a concrete provider.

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
