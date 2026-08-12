use async_trait::async_trait;
use shared::models::{DbStatus, EngineError};

/// Core storage engine interface providing database lifecycle and health operations.
#[async_trait]
pub trait StorageEngine: Send + Sync {
    /// Initializes the storage engine, directory structure, database file, and schema migrations.
    async fn initialize(&self) -> Result<(), EngineError>;

    /// Verifies database connectivity and operational health.
    async fn check_health(&self) -> Result<DbStatus, EngineError>;
}
