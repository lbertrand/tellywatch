use crate::traits::{CatalogStore, TmdbSeeder, TmdbValidator};
use async_trait::async_trait;
use shared::models::{EngineError, SyncOutcome, ValidatorError};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;

/// Mock implementation of `TmdbValidator` for unit and integration testing.
#[derive(Debug, Clone)]
pub struct MockTmdbValidator {
    is_valid: Arc<AtomicBool>,
    should_timeout: Arc<AtomicBool>,
    network_error: Arc<Mutex<Option<String>>>,
    api_error: Arc<Mutex<Option<(u16, String)>>>,
    last_validated_key: Arc<Mutex<Option<String>>>,
}

impl MockTmdbValidator {
    /// Creates a new `MockTmdbValidator` configured with default validation result.
    pub fn new(is_valid: bool) -> Self {
        Self {
            is_valid: Arc::new(AtomicBool::new(is_valid)),
            should_timeout: Arc::new(AtomicBool::new(false)),
            network_error: Arc::new(Mutex::new(None)),
            api_error: Arc::new(Mutex::new(None)),
            last_validated_key: Arc::new(Mutex::new(None)),
        }
    }

    /// Configures the mock to simulate a network timeout.
    pub fn with_timeout(self) -> Self {
        self.should_timeout.store(true, Ordering::SeqCst);
        self
    }

    /// Configures the mock to simulate a network error.
    pub fn with_network_error(self, message: impl Into<String>) -> Self {
        *self.network_error.try_lock().expect("lock error") = Some(message.into());
        self
    }

    /// Configures the mock to simulate an API error with status code and message.
    pub fn with_api_error(self, status: u16, message: impl Into<String>) -> Self {
        *self.api_error.try_lock().expect("lock error") = Some((status, message.into()));
        self
    }

    /// Updates the validation result on an existing mock instance.
    pub fn set_valid(&self, valid: bool) {
        self.is_valid.store(valid, Ordering::SeqCst);
    }

    /// Retrieves the last validated API key.
    pub async fn last_validated_key(&self) -> Option<String> {
        self.last_validated_key.lock().await.clone()
    }
}

#[async_trait]
impl TmdbValidator for MockTmdbValidator {
    async fn validate_key(&self, key: &str) -> Result<bool, ValidatorError> {
        *self.last_validated_key.lock().await = Some(key.to_string());

        if self.should_timeout.load(Ordering::SeqCst) {
            return Err(ValidatorError::Timeout);
        }

        if let Some(err_msg) = self.network_error.lock().await.as_ref() {
            return Err(ValidatorError::Network(err_msg.clone()));
        }

        if let Some((status, err_msg)) = self.api_error.lock().await.as_ref() {
            return Err(ValidatorError::Api {
                status: *status,
                message: err_msg.clone(),
            });
        }

        Ok(self.is_valid.load(Ordering::SeqCst))
    }
}

/// Mock implementation of `TmdbSeeder` for unit and integration testing.
#[derive(Debug, Clone)]
pub struct MockTmdbSeeder {
    outcome: Arc<Mutex<SyncOutcome>>,
    call_count: Arc<AtomicUsize>,
    last_force: Arc<AtomicBool>,
    fail_with_engine_error: Arc<Mutex<Option<EngineError>>>,
    is_syncing: Arc<AtomicBool>,
}

impl MockTmdbSeeder {
    /// Creates a new `MockTmdbSeeder` with default `SyncOutcome::Success`.
    pub fn new() -> Self {
        Self {
            outcome: Arc::new(Mutex::new(SyncOutcome::Success)),
            call_count: Arc::new(AtomicUsize::new(0)),
            last_force: Arc::new(AtomicBool::new(false)),
            fail_with_engine_error: Arc::new(Mutex::new(None)),
            is_syncing: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Configures the mock to return a specific `SyncOutcome`.
    pub fn with_outcome(self, outcome: SyncOutcome) -> Self {
        *self.outcome.try_lock().expect("lock error") = outcome;
        self
    }

    /// Configures the mock to simulate an active synchronization.
    pub fn with_syncing(self, is_syncing: bool) -> Self {
        self.is_syncing.store(is_syncing, Ordering::SeqCst);
        self
    }

    /// Mutates the active syncing state.
    pub fn set_syncing(&self, is_syncing: bool) {
        self.is_syncing.store(is_syncing, Ordering::SeqCst);
    }

    /// Configures the mock to fail with an `EngineError`.
    pub fn with_engine_error(self, error: EngineError) -> Self {
        *self.fail_with_engine_error.try_lock().expect("lock error") = Some(error);
        self
    }

    /// Returns the number of times `sync_catalog` was called.
    pub fn call_count(&self) -> usize {
        self.call_count.load(Ordering::SeqCst)
    }

    /// Returns the `force` flag passed to the last invocation.
    pub fn last_force(&self) -> bool {
        self.last_force.load(Ordering::SeqCst)
    }

    /// Mutates the outcome on an existing mock instance.
    pub fn set_outcome(&self, outcome: SyncOutcome) {
        *self.outcome.try_lock().expect("lock error") = outcome;
    }
}

impl Default for MockTmdbSeeder {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl TmdbSeeder for MockTmdbSeeder {
    fn is_syncing(&self) -> bool {
        self.is_syncing.load(Ordering::SeqCst)
    }

    async fn sync_catalog(
        &self,
        _store: &dyn CatalogStore,
        force: bool,
    ) -> Result<SyncOutcome, EngineError> {
        self.call_count.fetch_add(1, Ordering::SeqCst);
        self.last_force.store(force, Ordering::SeqCst);

        if let Some(err) = self.fail_with_engine_error.lock().await.as_ref() {
            return Err(err.clone());
        }

        let outcome = self.outcome.lock().await.clone();
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod when_validating_with_mock {
        use super::*;

        #[tokio::test]
        async fn returns_configured_valid_result() {
            let mock = MockTmdbValidator::new(true);
            let result = mock.validate_key("valid_api_key").await;
            assert_eq!(result, Ok(true));
            assert_eq!(
                mock.last_validated_key().await,
                Some("valid_api_key".to_string())
            );

            mock.set_valid(false);
            let result = mock.validate_key("invalid_key").await;
            assert_eq!(result, Ok(false));
        }

        #[tokio::test]
        async fn returns_configured_timeout() {
            let mock = MockTmdbValidator::new(true).with_timeout();
            let result = mock.validate_key("test_key").await;
            assert_eq!(result, Err(ValidatorError::Timeout));
        }

        #[tokio::test]
        async fn returns_configured_network_error() {
            let mock = MockTmdbValidator::new(true).with_network_error("connection refused");
            let result = mock.validate_key("test_key").await;
            assert_eq!(
                result,
                Err(ValidatorError::Network("connection refused".to_string()))
            );
        }

        #[tokio::test]
        async fn returns_configured_api_error() {
            let mock = MockTmdbValidator::new(true).with_api_error(500, "Internal Server Error");
            let result = mock.validate_key("test_key").await;
            assert_eq!(
                result,
                Err(ValidatorError::Api {
                    status: 500,
                    message: "Internal Server Error".to_string(),
                })
            );
        }

        #[tokio::test]
        async fn mock_tmdb_validator_clone_and_debug() {
            let mock = MockTmdbValidator::new(true);
            let cloned = mock.clone();
            assert_eq!(cloned.validate_key("test").await, Ok(true));
            let debug_str = format!("{cloned:?}");
            assert!(debug_str.contains("MockTmdbValidator"));
        }
    }

    mod when_seeding_with_mock {
        use super::*;
        use crate::mock::MockCatalogStore;

        #[tokio::test]
        async fn returns_default_success_outcome() {
            let mock = MockTmdbSeeder::new();
            let store = MockCatalogStore::new();
            let result = mock.sync_catalog(&store, false).await;
            assert_eq!(result, Ok(SyncOutcome::Success));
            assert_eq!(mock.call_count(), 1);
            assert!(!mock.last_force());
        }

        #[tokio::test]
        async fn returns_configured_outcome_and_tracks_force() {
            let mock =
                MockTmdbSeeder::default().with_outcome(SyncOutcome::Failed("Offline".to_string()));
            let store = MockCatalogStore::new();
            let result = mock.sync_catalog(&store, true).await;
            assert_eq!(result, Ok(SyncOutcome::Failed("Offline".to_string())));
            assert_eq!(mock.call_count(), 1);
            assert!(mock.last_force());

            mock.set_outcome(SyncOutcome::Success);
            assert_eq!(
                mock.sync_catalog(&store, false).await,
                Ok(SyncOutcome::Success)
            );
            assert_eq!(mock.call_count(), 2);
        }

        #[tokio::test]
        async fn returns_configured_engine_error() {
            let mock = MockTmdbSeeder::new().with_engine_error(EngineError::DatabaseError(
                "Simulated DB failure".to_string(),
            ));
            let store = MockCatalogStore::new();
            let result = mock.sync_catalog(&store, false).await;
            assert!(matches!(result, Err(EngineError::DatabaseError(_))));
        }

        #[test]
        fn mock_tmdb_seeder_clone_and_debug() {
            let mock = MockTmdbSeeder::new();
            let cloned = mock.clone();
            let debug_str = format!("{cloned:?}");
            assert!(debug_str.contains("MockTmdbSeeder"));
        }
    }
}
