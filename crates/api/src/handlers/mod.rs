//! HTTP handlers. All incoming data is validated by serde + validator.

pub mod agents;
pub mod channels;
pub mod events;
pub mod health;
pub mod members;
pub mod model;
pub mod secrets;
pub mod sessions;
pub mod settings;
pub mod tools;
pub mod workspaces;

pub use agents::{archive_agent, create_agent, get_agent, list_agents, update_agent};
pub use channels::{
    create_channel, delete_channel, get_thread, list_channels, list_messages, post_message,
    rename_channel,
};
pub use events::list_events;
pub use health::health;
pub use members::list_members;
pub use model::{call_model, list_providers};
pub use secrets::{create_secret, delete_secret, list_secrets};
pub use sessions::{
    delete_session_input, get_session, list_sessions, post_session_answer, post_session_input,
    stop_session,
};
pub use settings::{delete_setting, get_resolved, list_catalog, list_settings, put_setting};
pub use tools::list_tools;
pub use workspaces::list_workspaces;
