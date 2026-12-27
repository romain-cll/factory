//! Types and errors shared between the API and the desktop app.

pub mod cascade;
pub mod crypto;
pub mod error;
pub mod identity;
pub mod jwt;
pub mod license;
pub mod model;
pub mod projection;
pub mod search;
pub mod settings;
pub mod tool;
pub mod transcript;
pub mod types;

pub use error::AppError;
