use async_trait::async_trait;
use shared::models::{DbStatus, EngineError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::traits::StorageEngine;

/// In-memory mock implementation of `StorageEngine` for testing.
#[derive(Debug, Clone)]
pub struct MockStorageEngine {
    health_status: Arc<Mutex<DbStatus>>,
    fail_initialize: Arc<AtomicBool>,
    initialized: Arc<AtomicBool>,
}

impl MockStorageEngine {
    /// Creates a new `MockStorageEngine` with default `DbStatus::Connected`.
    pub fn new() -> Self {
        Self {
            health_status: Arc::new(Mutex::new(DbStatus::Connected)),
            fail_initialize: Arc::new(AtomicBool::new(false)),
            initialized: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Configures the health status returned by `check_health`.
    pub fn with_health_status(self, status: DbStatus) -> Self {
        if let Ok(mut guard) = self.health_status.lock() {
            *guard = status;
        }
        self
    }

    /// Configures whether `initialize()` should fail.
    pub fn with_initialize_failure(self, fail: bool) -> Self {
        self.fail_initialize.store(fail, Ordering::SeqCst);
        self
    }

    /// Returns whether `initialize()` was called.
    pub fn is_initialized(&self) -> bool {
        self.initialized.load(Ordering::SeqCst)
    }
}

impl Default for MockStorageEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StorageEngine for MockStorageEngine {
    async fn initialize(&self) -> Result<(), EngineError> {
        if self.fail_initialize.load(Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock initialization failure".to_string(),
            ));
        }
        self.initialized.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn check_health(&self) -> Result<DbStatus, EngineError> {
        let guard = self
            .health_status
            .lock()
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        Ok(guard.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mock_storage_engine_default_behavior() {
        let engine = MockStorageEngine::new();
        assert!(!engine.is_initialized());
        assert!(engine.initialize().await.is_ok());
        assert!(engine.is_initialized());
        assert_eq!(engine.check_health().await.unwrap(), DbStatus::Connected);
    }

    #[tokio::test]
    async fn test_mock_storage_engine_configurable_health() {
        let engine = MockStorageEngine::new().with_health_status(DbStatus::Disconnected);
        assert_eq!(engine.check_health().await.unwrap(), DbStatus::Disconnected);
    }

    #[tokio::test]
    async fn test_mock_storage_engine_initialize_failure() {
        let engine = MockStorageEngine::new().with_initialize_failure(true);
        let result = engine.initialize().await;
        assert!(result.is_err());
        match result {
            Err(EngineError::DatabaseError(error_message)) => {
                assert_eq!(error_message, "Mock initialization failure")
            }
            _ => panic!("Expected EngineError::DatabaseError"),
        }
    }

    #[test]
    fn test_mock_storage_engine_default_trait() {
        let engine = MockStorageEngine::default();
        assert!(!engine.is_initialized());
    }

    #[tokio::test]
    async fn test_mock_storage_engine_clone_and_error_status() {
        let engine = MockStorageEngine::new()
            .with_health_status(DbStatus::Error("disk corrupted".to_string()));
        let cloned = engine.clone();
        assert_eq!(
            cloned.check_health().await.unwrap(),
            DbStatus::Error("disk corrupted".to_string())
        );
        let debug_str = format!("{cloned:?}");
        assert!(debug_str.contains("MockStorageEngine"));
    }

    #[tokio::test]
    async fn test_mock_storage_engine_success_initialization_flow() {
        let engine = MockStorageEngine::new()
            .with_initialize_failure(false)
            .with_health_status(DbStatus::Connected);
        assert!(!engine.is_initialized());
        assert!(engine.initialize().await.is_ok());
        assert!(engine.is_initialized());
    }
}
