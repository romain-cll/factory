//! HTTP handlers. All incoming data is validated by serde + validator.

pub mod agents;
pub mod channels;
pub mod health;
pub mod model;
pub mod runs;
pub mod secrets;
pub mod workspaces;

pub use agents::{create_agent, get_agent, list_agents};
pub use channels::{
    create_channel, delete_channel, list_channels, list_messages, post_message, rename_channel,
};
pub use health::health;
pub use model::{call_model, list_providers};
pub use runs::{create_run, get_run, list_runs};
pub use secrets::{create_secret, delete_secret, list_secrets};
pub use workspaces::list_workspaces;
