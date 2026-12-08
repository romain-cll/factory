//! HTTP handlers. All incoming data is validated by serde + validator.

mod agents;
mod channels;
mod health;
mod model;
mod runs;
mod secrets;

pub use agents::{create_agent, get_agent, list_agents};
pub use channels::{create_channel, list_channels, list_messages, post_message};
pub use health::health;
pub use model::{call_model, list_providers};
pub use runs::{create_run, get_run, list_runs};
pub use secrets::{create_secret, delete_secret, list_secrets};
