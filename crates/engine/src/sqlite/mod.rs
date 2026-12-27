use async_trait::async_trait;
use shared::models::{DbStatus, EngineError};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{ConnectOptions, Pool, Sqlite};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

use crate::traits::StorageEngine;

pub mod availability;
pub mod backup;
pub mod backup_swap;
pub mod catalog;
pub mod catalog_mapping;
pub mod dashboard;
pub mod dashboard_mapping;
pub mod details;
pub mod details_mapping;
pub mod epg;
pub mod ignored;
pub mod provider_ingest;
pub mod queue;
pub mod schedule;
pub mod streaming_availability;
pub mod subscriptions;
pub mod watchlist;

/// SQLite database storage engine implementation with WAL mode and embedded migrations.
#[derive(Debug, Clone)]
pub struct SqliteEngine {
    db_path: PathBuf,
    pub(crate) pool: Arc<RwLock<Option<Pool<Sqlite>>>>,
}

impl SqliteEngine {
    /// Creates a new `SqliteEngine` instance targeting the specified database path.
    pub fn new(db_path: impl Into<PathBuf>) -> Self {
        Self {
            db_path: db_path.into(),
            pool: Arc::new(RwLock::new(None)),
        }
    }

    /// Returns the default database path `~/.tellywatch/tellywatch.db`.
    pub fn default_path() -> Result<PathBuf, EngineError> {
        let home = dirs::home_dir().ok_or_else(|| {
            EngineError::DatabaseError("Unable to locate user home directory".to_string())
        })?;
        Ok(home.join(".tellywatch").join("tellywatch.db"))
    }

    /// Creates a new `SqliteEngine` using the default database path.
    pub fn new_default() -> Result<Self, EngineError> {
        Ok(Self::new(Self::default_path()?))
    }

    /// Returns the path to the database file.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Returns the active SQLite connection pool if initialized.
    pub async fn pool(&self) -> Option<Pool<Sqlite>> {
        self.pool.read().await.clone()
    }

    /// Performs a non-blocking SQLite WAL checkpoint to transfer committed WAL pages back to the database.
    pub async fn wal_checkpoint(&self) -> Result<(), EngineError> {
        let pool = self
            .pool()
            .await
            .ok_or_else(|| EngineError::DatabaseError("Database pool uninitialized".to_string()))?;
        sqlx::query("PRAGMA wal_checkpoint(PASSIVE)")
            .execute(&pool)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        Ok(())
    }

    /// Performs a truncating SQLite WAL checkpoint to reclaim WAL disk space when idle or shutting down.
    pub async fn wal_checkpoint_truncate(&self) -> Result<(), EngineError> {
        let pool = self
            .pool()
            .await
            .ok_or_else(|| EngineError::DatabaseError("Database pool uninitialized".to_string()))?;
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&pool)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        Ok(())
    }
}

/// Embedded SQLite migration runner for the engine schema.
pub struct SqliteMigrator;

impl SqliteMigrator {
    /// Returns the embedded SQLx migrator for `./migrations`.
    pub fn migrator() -> sqlx::migrate::Migrator {
        sqlx::migrate!("./migrations")
    }

    /// Checks whether a migration with the specified version number is registered.
    pub fn has_migration(version: i64) -> bool {
        Self::migrator().iter().any(|m| m.version == version)
    }

    /// Executes all pending migrations against the provided SQLite connection pool.
    pub async fn run(pool: &Pool<Sqlite>) -> Result<(), EngineError> {
        Self::migrator().run(pool).await.map_err(|error| {
            EngineError::MigrationError(format!("Failed to run migrations: {error}"))
        })
    }

    /// Executes migrations up to and including the specified version against the provided SQLite connection pool.
    pub async fn run_up_to(pool: &Pool<Sqlite>, max_version: i64) -> Result<(), EngineError> {
        let mut migrator = Self::migrator();
        let filtered: Vec<_> = migrator
            .iter()
            .filter(|m| m.version <= max_version)
            .cloned()
            .collect();
        migrator.migrations = std::borrow::Cow::Owned(filtered);
        migrator.run(pool).await.map_err(|error| {
            EngineError::MigrationError(format!("Failed to run migrations: {error}"))
        })
    }
}

impl SqliteEngine {
    /// Opens a WAL-configured SQLite connection pool against `self.db_path`.
    pub(crate) async fn open_wal_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        let connect_options = SqliteConnectOptions::new()
            .filename(&self.db_path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(std::time::Duration::from_secs(30))
            .pragma("wal_autocheckpoint", "1000")
            .pragma("temp_store", "MEMORY")
            .pragma("mmap_size", "268435456")
            .pragma("cache_size", "-64000")
            .log_slow_statements(
                tracing::log::LevelFilter::Warn,
                std::time::Duration::from_secs(1),
            );

        SqlitePoolOptions::new()
            .max_connections(24)
            .acquire_timeout(std::time::Duration::from_secs(30))
            .connect_with(connect_options)
            .await
            .map_err(|error| {
                EngineError::DatabaseError(format!("Failed to connect to SQLite: {error}"))
            })
    }

    /// Initializes SQLite storage engine and executes migrations up to and including the specified version.
    pub async fn initialize_up_to(&self, max_version: i64) -> Result<(), EngineError> {
        if let Some(parent) = self.db_path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|error| {
                EngineError::DatabaseError(format!("Failed to create database directory: {error}"))
            })?;
        }

        let pool = self.open_wal_pool().await?;

        SqliteMigrator::run_up_to(&pool, max_version).await?;

        info!(path = %self.db_path.display(), "SQLite storage engine initialized with WAL mode");

        let mut guard = self.pool.write().await;
        *guard = Some(pool);

        Ok(())
    }
}

#[async_trait]
impl StorageEngine for SqliteEngine {
    async fn initialize(&self) -> Result<(), EngineError> {
        self.initialize_up_to(i64::MAX).await
    }

    async fn check_health(&self) -> Result<DbStatus, EngineError> {
        let guard = self.pool.read().await;
        let pool = match guard.as_ref() {
            Some(pool) => pool,
            None => return Ok(DbStatus::Disconnected),
        };

        match sqlx::query("SELECT 1").execute(pool).await {
            Ok(_) => Ok(DbStatus::Connected),
            Err(error) => Ok(DbStatus::Error(error.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn wal_checkpoint_truncate_succeeds_after_write() {
        let dir = tempfile::tempdir().unwrap();
        let engine = SqliteEngine::new(dir.path().join("wal_truncate_test.db"));
        engine.initialize().await.unwrap();

        let pool = engine.pool().await.unwrap();
        sqlx::query("CREATE TABLE IF NOT EXISTS wal_probe (id INTEGER PRIMARY KEY)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO wal_probe (id) VALUES (1)")
            .execute(&pool)
            .await
            .unwrap();

        engine.wal_checkpoint_truncate().await.unwrap();
    }
}
