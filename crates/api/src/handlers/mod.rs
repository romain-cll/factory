//! Handlers HTTP. Toute donnée entrante est validée par serde + validator.

mod agents;
mod groups;
mod health;
mod model;
mod runs;
mod secrets;

pub use agents::{create_agent, get_agent, list_agents};
pub use groups::{create_group, get_group, list_groups};
pub use health::health;
pub use model::{call_model, list_providers};
pub use runs::{create_run, get_run, list_runs};
pub use secrets::{create_secret, delete_secret, list_secrets};
