use async_trait::async_trait;
use shared::models::{EngineError, ProviderInfo, ScheduleItem};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::traits::{ScheduleProvider, SubscriptionStore};

/// In-memory mock implementation of `ScheduleProvider` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockScheduleProvider {
    items: Arc<RwLock<Vec<ScheduleItem>>>,
    fail: Arc<AtomicBool>,
}

impl MockScheduleProvider {
    pub fn new() -> Self {
        Self {
            items: Arc::new(RwLock::new(Vec::new())),
            fail: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn with_items(items: Vec<ScheduleItem>) -> Self {
        Self {
            items: Arc::new(RwLock::new(items)),
            fail: Arc::new(AtomicBool::new(false)),
        }
    }

    pub async fn set_items(&self, items: Vec<ScheduleItem>) {
        let mut guard = self.items.write().await;
        *guard = items;
    }

    pub async fn set_failure(&self, fail: bool) {
        self.fail.store(fail, Ordering::SeqCst);
    }
}

#[async_trait]
impl ScheduleProvider for MockScheduleProvider {
    async fn fetch_schedule(
        &self,
        _region: &str,
        _providers: &[ProviderInfo],
        _subscription_store: &dyn SubscriptionStore,
    ) -> Result<Vec<ScheduleItem>, EngineError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(EngineError::ConnectionFailed(
                "Mock TVMaze schedule fetch failed".to_string(),
            ));
        }
        Ok(self.items.read().await.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mock_schedule_provider_constructors() {
        let mock = MockScheduleProvider::with_items(vec![ScheduleItem {
            id: "1".into(),
            show_title: "Title".into(),
            episode_title: "Ep".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2024-01-01".into(),
            air_time: "20:00".into(),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            is_free_to_air: true,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: None,
            show_id: None,
        }]);

        let store = crate::mock::MockSubscriptionStore::new();
        let items = mock.fetch_schedule("GB", &[], &store).await.unwrap();
        assert_eq!(items.len(), 1);

        let default_mock = MockScheduleProvider::default();
        assert_eq!(
            default_mock
                .fetch_schedule("GB", &[], &store)
                .await
                .unwrap()
                .len(),
            0
        );
    }
}
