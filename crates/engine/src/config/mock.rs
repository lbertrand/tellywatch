use async_trait::async_trait;
use shared::models::{ConfigError, GoogleDriveConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::traits::ConfigStore;

/// In-memory mock implementation of `ConfigStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockConfigStore {
    key: Arc<RwLock<Option<String>>>,
    region: Arc<RwLock<Option<String>>>,
    concurrency: Arc<RwLock<Option<usize>>>,
    google_drive: Arc<RwLock<GoogleDriveConfig>>,
    xmltv_epg_url: Arc<RwLock<Option<String>>>,
    streaming_availability_api_key: Arc<RwLock<Option<String>>>,
    streaming_availability_use_rapidapi: Arc<AtomicBool>,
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
            region: Arc::new(RwLock::new(None)),
            concurrency: Arc::new(RwLock::new(None)),
            google_drive: Arc::new(RwLock::new(GoogleDriveConfig::default())),
            xmltv_epg_url: Arc::new(RwLock::new(None)),
            streaming_availability_api_key: Arc::new(RwLock::new(None)),
            streaming_availability_use_rapidapi: Arc::new(AtomicBool::new(false)),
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
    pub fn with_concurrency(mut self, concurrency: usize) -> Self {
        self.concurrency = Arc::new(RwLock::new(Some(concurrency)));
        self
    }

    /// Pre-configures a region code.
    pub fn with_region<S: Into<String>>(mut self, region: S) -> Self {
        self.region = Arc::new(RwLock::new(Some(region.into())));
        self
    }

    /// Pre-configures Google Drive OAuth and backup settings.
    pub fn with_google_drive_config(mut self, config: GoogleDriveConfig) -> Self {
        self.google_drive = Arc::new(RwLock::new(config));
        self
    }

    /// Pre-configures an XMLTV EPG feed URL.
    pub fn with_xmltv_epg_url<S: Into<String>>(mut self, url: S) -> Self {
        self.xmltv_epg_url = Arc::new(RwLock::new(Some(url.into())));
        self
    }

    /// Pre-configures a Streaming Availability API key.
    pub fn with_streaming_availability_api_key<S: Into<String>>(mut self, key: S) -> Self {
        self.streaming_availability_api_key = Arc::new(RwLock::new(Some(key.into())));
        self
    }

    /// Pre-configures whether RapidAPI headers/host should be used for Streaming Availability.
    pub fn with_streaming_availability_use_rapidapi(self, use_rapidapi: bool) -> Self {
        self.streaming_availability_use_rapidapi
            .store(use_rapidapi, Ordering::SeqCst);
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

    async fn get_region(&self) -> Result<String, ConfigError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock get failure".to_string()));
        }
        let guard = self.region.read().await;
        Ok(guard.clone().unwrap_or_else(|| "GB".to_string()))
    }

    async fn set_region(&self, region: &str) -> Result<(), ConfigError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock set failure".to_string()));
        }
        let mut guard = self.region.write().await;
        *guard = Some(region.to_string());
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

    async fn get_google_drive_config(&self) -> Result<GoogleDriveConfig, ConfigError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock get failure".to_string()));
        }
        let guard = self.google_drive.read().await;
        Ok(guard.clone())
    }

    async fn set_google_drive_config(&self, config: &GoogleDriveConfig) -> Result<(), ConfigError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock set failure".to_string()));
        }
        let mut guard = self.google_drive.write().await;
        *guard = config.clone();
        Ok(())
    }

    async fn get_xmltv_epg_url(&self) -> Result<Option<String>, ConfigError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock get failure".to_string()));
        }
        Ok(self.xmltv_epg_url.read().await.clone())
    }

    async fn set_xmltv_epg_url(&self, url: Option<&str>) -> Result<(), ConfigError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock set failure".to_string()));
        }
        *self.xmltv_epg_url.write().await = url.map(str::to_string);
        Ok(())
    }

    async fn get_streaming_availability_api_key(&self) -> Result<Option<String>, ConfigError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock get failure".to_string()));
        }
        Ok(self.streaming_availability_api_key.read().await.clone())
    }

    async fn set_streaming_availability_api_key(
        &self,
        key: Option<&str>,
    ) -> Result<(), ConfigError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock set failure".to_string()));
        }
        *self.streaming_availability_api_key.write().await =
            key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
        Ok(())
    }

    async fn get_streaming_availability_use_rapidapi(&self) -> Result<bool, ConfigError> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock get failure".to_string()));
        }
        Ok(self
            .streaming_availability_use_rapidapi
            .load(Ordering::SeqCst))
    }

    async fn set_streaming_availability_use_rapidapi(
        &self,
        use_rapidapi: bool,
    ) -> Result<(), ConfigError> {
        if self.fail_set.load(Ordering::SeqCst) {
            return Err(ConfigError::IoError("Mock set failure".to_string()));
        }
        self.streaming_availability_use_rapidapi
            .store(use_rapidapi, Ordering::SeqCst);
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

    #[tokio::test]
    async fn test_mock_config_store_region() {
        let store = MockConfigStore::new();
        assert_eq!(store.get_region().await.unwrap(), "GB");

        store.set_region("FR").await.unwrap();
        assert_eq!(store.get_region().await.unwrap(), "FR");

        let store_with_region = MockConfigStore::new().with_region("US");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        assert_eq!(store_with_region.get_region().await.unwrap(), "US");
    }
}
