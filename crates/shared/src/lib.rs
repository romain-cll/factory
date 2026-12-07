//! Types et erreurs partagés entre l'API et le desktop.

pub mod cascade;
pub mod crypto;
pub mod error;
pub mod identity;
pub mod jwt;
pub mod license;
pub mod model;
pub mod types;

pub use error::AppError;
