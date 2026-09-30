use async_trait::async_trait;
use shared::models::ConfigError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::traits::ConfigStore;

/// In-memory mock implementation of `ConfigStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockConfigStore {
    key: Arc<RwLock<Option<String>>>,
    concurrency: Arc<RwLock<Option<usize>>>,
    fail_get: Arc<AtomicBool>,
    fail_set: Arc<AtomicBool>,
}

impl MockConfigStore {
    /// Creates a new `MockConfigStore` with no key configured.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new `MockConfigStore` pre-configured with a specific key.
    pub fn with_key<S: Into<String>>(key: S) -> Self {
        Self {
            key: Arc::new(RwLock::new(Some(key.into()))),
            concurrency: Arc::new(RwLock::new(None)),
            fail_get: Arc::new(AtomicBool::new(false)),
            fail_set: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Configures whether `get_tmdb_api_key()` should return an error.
    pub fn with_get_failure(self, fail: bool) -> Self {
        self.fail_get.store(fail, Ordering::SeqCst);
        self
    }

    /// Configures whether `set_tmdb_api_key()` should return an error.
    pub fn with_set_failure(self, fail: bool) -> Self {
        self.fail_set.store(fail, Ordering::SeqCst);
        self
    }

    /// Pre-configures a concurrency level.
    pub fn with_concurrency(self, concurrency: usize) -> Self {
        let concurrency_arc = self.concurrency.clone();
        tokio::spawn(async move {
            *concurrency_arc.write().await = Some(concurrency);
        });
        self
    }
}

#[async_trait]
impl ConfigStore for MockConfigStore {
    async fn get_tmdb_api_key(&self) -> Result<Option<String>, ConfigError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock get failure".to_string()));
        }
        let guard = self.key.read().await;
        Ok(guard.clone())
    }

    async fn set_tmdb_api_key(&self, key: &str) -> Result<(), ConfigError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock set failure".to_string()));
        }
        let mut guard = self.key.write().await;
        *guard = Some(key.to_string());
        Ok(())
    }

    async fn get_prefetch_concurrency(&self) -> Result<Option<usize>, ConfigError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock get failure".to_string()));
        }
        let guard = self.concurrency.read().await;
        Ok(*guard)
    }

    async fn set_prefetch_concurrency(&self, concurrency: usize) -> Result<(), ConfigError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock set failure".to_string()));
        }
        let mut guard = self.concurrency.write().await;
        *guard = Some(concurrency);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mock_config_store_default_empty() {
        let store = MockConfigStore::new();
        assert_eq!(store.get_tmdb_api_key().await.unwrap(), None);
    }

    #[tokio::test]
    async fn test_mock_config_store_with_key() {
        let store = MockConfigStore::with_key("secret123");
        assert_eq!(
            store.get_tmdb_api_key().await.unwrap(),
            Some("secret123".to_string())
        );
    }

    #[tokio::test]
    async fn test_mock_config_store_set_key() {
        let store = MockConfigStore::new();
        store.set_tmdb_api_key("new_key").await.unwrap();
        assert_eq!(
            store.get_tmdb_api_key().await.unwrap(),
            Some("new_key".to_string())
        );
    }

    #[tokio::test]
    async fn test_mock_config_store_failures() {
        let store = MockConfigStore::new()
            .with_get_failure(true)
            .with_set_failure(true);
        assert!(store.get_tmdb_api_key().await.is_err());
        assert!(store.set_tmdb_api_key("key").await.is_err());
    }

    #[tokio::test]
    async fn test_mock_config_store_clone_and_debug() {
        let store = MockConfigStore::with_key("cloned_key");
        let cloned = store.clone();
        assert_eq!(
            cloned.get_tmdb_api_key().await.unwrap(),
            Some("cloned_key".to_string())
        );
        let debug_str = format!("{cloned:?}");
        assert!(debug_str.contains("MockConfigStore"));
    }

    #[tokio::test]
    async fn test_mock_config_store_individual_failures() {
        let store_get_fail = MockConfigStore::new().with_get_failure(true);
        assert!(store_get_fail.get_tmdb_api_key().await.is_err());
        assert!(store_get_fail.set_tmdb_api_key("ok").await.is_ok());

        let store_set_fail = MockConfigStore::new().with_set_failure(true);
        assert!(store_set_fail.set_tmdb_api_key("err").await.is_err());
        assert!(store_set_fail.get_tmdb_api_key().await.is_ok());
    }
}
