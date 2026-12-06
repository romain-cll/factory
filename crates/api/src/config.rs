//! Configuration chargée depuis config/*.toml + variables d'environnement (préfixe FACTORY_).

use config::{Config as RawConfig, ConfigError, Environment, File};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub database_url: String,
}

fn default_host() -> String {
    "127.0.0.1".to_string()
}

fn default_port() -> u16 {
    8080
}

impl Config {
    pub fn load() -> Result<Self, ConfigError> {
        let env = std::env::var("FACTORY_ENV").unwrap_or_else(|_| "development".to_string());

        RawConfig::builder()
            .add_source(File::with_name("config/default.toml").required(false))
            .add_source(File::with_name(&format!("config/{env}.toml")).required(false))
            .add_source(File::with_name("config/local.toml").required(false))
            .add_source(Environment::with_prefix("FACTORY").separator("__"))
            .build()?
            .try_deserialize()
    }
}
