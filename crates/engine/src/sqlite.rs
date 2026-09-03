use async_trait::async_trait;
use shared::models::{DbStatus, EngineError};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Pool, Sqlite};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

use crate::traits::StorageEngine;

/// SQLite database storage engine implementation with WAL mode and embedded migrations.
#[derive(Debug, Clone)]
pub struct SqliteEngine {
    db_path: PathBuf,
    pool: Arc<RwLock<Option<Pool<Sqlite>>>>,
}

impl SqliteEngine {
    /// Creates a new `SqliteEngine` instance targeting the specified database path.
    pub fn new(db_path: impl Into<PathBuf>) -> Self {
        Self {
            db_path: db_path.into(),
            pool: Arc::new(RwLock::new(None)),
        }
    }

    /// Returns the default database path `~/.warpstream/warpstream.db`.
    pub fn default_path() -> Result<PathBuf, EngineError> {
        let home = dirs::home_dir().ok_or_else(|| {
            EngineError::DatabaseError("Unable to locate user home directory".to_string())
        })?;
        Ok(home.join(".warpstream").join("warpstream.db"))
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
}

#[async_trait]
impl StorageEngine for SqliteEngine {
    async fn initialize(&self) -> Result<(), EngineError> {
        if let Some(parent) = self.db_path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|error| {
                EngineError::DatabaseError(format!("Failed to create database directory: {error}"))
            })?;
        }

        let connect_options = SqliteConnectOptions::new()
            .filename(&self.db_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(connect_options)
            .await
            .map_err(|error| {
                EngineError::DatabaseError(format!("Failed to connect to SQLite: {error}"))
            })?;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|error| {
                EngineError::MigrationError(format!("Failed to run migrations: {error}"))
            })?;

        info!(path = %self.db_path.display(), "SQLite storage engine initialized with WAL mode");

        let mut guard = self.pool.write().await;
        *guard = Some(pool);

        Ok(())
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
    async fn test_sqlite_engine_uninitialized_health() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_uninit.db");
        let engine = SqliteEngine::new(&db_path);

        assert_eq!(engine.db_path(), db_path);
        assert!(engine.pool().await.is_none());
        assert_eq!(engine.check_health().await.unwrap(), DbStatus::Disconnected);
    }

    #[tokio::test]
    async fn test_sqlite_engine_initialize_and_health() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("nested").join("test_init.db");
        let engine = SqliteEngine::new(&db_path);

        assert!(engine.initialize().await.is_ok());
        assert!(db_path.exists());
        assert!(engine.pool().await.is_some());
        assert_eq!(engine.check_health().await.unwrap(), DbStatus::Connected);

        // Verify WAL mode PRAGMA
        let pool = engine.pool().await.unwrap();
        let row: (String,) = sqlx::query_as("PRAGMA journal_mode")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(row.0.to_lowercase(), "wal");

        // Verify migration executed (schema_metadata table exists)
        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM schema_metadata")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(count.0 >= 1);
    }

    #[tokio::test]
    async fn test_sqlite_engine_default_path_resolution() {
        let default_path = SqliteEngine::default_path();
        assert!(default_path.is_ok());
        let path = default_path.unwrap();
        assert!(path.to_string_lossy().contains(".warpstream"));
        assert!(path.to_string_lossy().ends_with("warpstream.db"));

        let engine = SqliteEngine::new_default();
        assert!(engine.is_ok());
        assert_eq!(engine.unwrap().db_path(), path);
    }

    #[tokio::test]
    async fn test_sqlite_engine_initialize_invalid_path_error() {
        // Use a path that cannot be created as a directory (e.g., path under a file)
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("blocking_file");
        tokio::fs::write(&file_path, b"data").await.unwrap();

        let db_path = file_path.join("invalid_sub_dir").join("db.sqlite");
        let engine = SqliteEngine::new(&db_path);

        let result = engine.initialize().await;
        assert!(result.is_err());
        match result {
            Err(EngineError::DatabaseError(error_message)) => {
                assert!(error_message.contains("Failed to create database directory"));
            }
            _ => panic!("Expected EngineError::DatabaseError"),
        }
    }

    #[tokio::test]
    async fn test_sqlite_engine_check_health_pool_closed() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("closed_pool.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        // Close the pool manually
        if let Some(pool) = engine.pool().await {
            pool.close().await;
        }

        let health = engine.check_health().await.unwrap();
        match health {
            DbStatus::Error(error_message) => assert!(!error_message.is_empty()),
            DbStatus::Disconnected => {}
            _ => panic!(
                "Expected DbStatus::Error or Disconnected for closed pool, got {:?}",
                health
            ),
        }
    }

    #[tokio::test]
    async fn test_sqlite_engine_clone_and_debug() {
        let engine = SqliteEngine::new("/tmp/test.db");
        let cloned = engine.clone();
        assert_eq!(cloned.db_path(), engine.db_path());
        let debug_str = format!("{cloned:?}");
        assert!(debug_str.contains("SqliteEngine"));
    }

    #[tokio::test]
    async fn test_sqlite_engine_wal_mode_and_query_execution() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("wal_test.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        let pool = engine.pool().await.expect("Pool should be initialized");
        let journal_mode: (String,) = sqlx::query_as("PRAGMA journal_mode;")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(journal_mode.0.to_lowercase(), "wal");

        let health = engine.check_health().await.unwrap();
        assert_eq!(health, DbStatus::Connected);
    }
}
