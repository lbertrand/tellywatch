use async_trait::async_trait;
pub use shared::models::{ConfigError, ValidatorError};
use shared::models::{DbStatus, EngineError};

/// Core storage engine interface providing database lifecycle and health operations.
#[async_trait]
pub trait StorageEngine: Send + Sync {
    /// Initializes the storage engine, directory structure, database file, and schema migrations.
    async fn initialize(&self) -> Result<(), EngineError>;

    /// Verifies database connectivity and operational health.
    async fn check_health(&self) -> Result<DbStatus, EngineError>;
}

/// Configuration persistence interface for reading and writing app configuration.
#[async_trait]
pub trait ConfigStore: Send + Sync {
    /// Retrieves the stored TMDB API key, returning `Ok(None)` if no key is configured or file doesn't exist.
    async fn get_tmdb_api_key(&self) -> Result<Option<String>, ConfigError>;

    /// Persists the TMDB API key, creating required directories and file if needed.
    async fn set_tmdb_api_key(&self, key: &str) -> Result<(), ConfigError>;
}

/// TMDB API key validation interface.
#[async_trait]
pub trait TmdbValidator: Send + Sync {
    /// Validates an API key against the TMDB API.
    /// Returns `Ok(true)` if valid, `Ok(false)` if invalid/unauthorized, or `Err(ValidatorError)` on network/server failure.
    async fn validate_key(&self, key: &str) -> Result<bool, ValidatorError>;
}
