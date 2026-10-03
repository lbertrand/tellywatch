use async_trait::async_trait;
use shared::models::{EngineError, ScheduleItem};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::shell::TmdbWatchProvider;
use crate::traits::MetadataProvider;

/// Test double for `MetadataProvider`.
#[derive(Debug, Clone, Default)]
pub struct MockMetadataProvider {
    items: Arc<RwLock<Vec<ScheduleItem>>>,
    should_fail: Arc<RwLock<Option<EngineError>>>,
    available_providers: Arc<RwLock<Vec<TmdbWatchProvider>>>,
    requested_regions: Arc<RwLock<Vec<String>>>,
}

impl MockMetadataProvider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_items(items: Vec<ScheduleItem>) -> Self {
        Self {
            items: Arc::new(RwLock::new(items)),
            ..Self::default()
        }
    }

    pub fn with_error(error: EngineError) -> Self {
        Self {
            should_fail: Arc::new(RwLock::new(Some(error))),
            ..Self::default()
        }
    }

    pub fn with_available_providers(providers: Vec<TmdbWatchProvider>) -> Self {
        Self {
            available_providers: Arc::new(RwLock::new(providers)),
            ..Self::default()
        }
    }

    pub async fn set_items(&self, items: Vec<ScheduleItem>) {
        let mut guard = self.items.write().await;
        *guard = items;
    }

    pub async fn set_error(&self, error: Option<EngineError>) {
        let mut guard = self.should_fail.write().await;
        *guard = error;
    }

    /// Regions passed to `fetch_available_providers`, in call order.
    pub async fn requested_regions(&self) -> Vec<String> {
        self.requested_regions.read().await.clone()
    }
}

#[async_trait]
impl MetadataProvider for MockMetadataProvider {
    async fn fetch_streaming_schedule(
        &self,
        _api_key: &str,
        providers: &[String],
    ) -> Result<Vec<ScheduleItem>, EngineError> {
        if let Some(err) = self.should_fail.read().await.clone() {
            return Err(err);
        }
        if providers.is_empty() {
            return Ok(Vec::new());
        }
        let items = self.items.read().await.clone();
        let filtered: Vec<ScheduleItem> = items
            .into_iter()
            .filter(|item| providers.contains(&item.provider_id))
            .collect();
        Ok(filtered)
    }

    async fn fetch_available_providers(
        &self,
        _api_key: &str,
        region: &str,
    ) -> Result<Vec<TmdbWatchProvider>, EngineError> {
        self.requested_regions
            .write()
            .await
            .push(region.to_string());
        if let Some(err) = self.should_fail.read().await.clone() {
            return Err(err);
        }
        Ok(self.available_providers.read().await.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mock_metadata_provider_methods() {
        let provider = MockMetadataProvider::new();
        let items = provider.fetch_streaming_schedule("key", &[]).await.unwrap();
        assert!(items.is_empty());

        let test_item = ScheduleItem {
            id: "tmdb_1".into(),
            show_title: "Ted Lasso".into(),
            episode_title: "Drop".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2024-05-13".into(),
            air_time: "00:00".into(),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            is_free_to_air: false,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: None,
            show_id: None,
        };

        let provider_with_items = MockMetadataProvider::with_items(vec![test_item.clone()]);
        let res = provider_with_items
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await
            .unwrap();
        assert_eq!(res.len(), 1);

        provider_with_items.set_items(vec![]).await;
        let res2 = provider_with_items
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await
            .unwrap();
        assert_eq!(res2.len(), 0);

        let provider_with_error =
            MockMetadataProvider::with_error(EngineError::ConnectionFailed("429".into()));
        let err_res = provider_with_error
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await;
        assert!(err_res.is_err());

        provider_with_error.set_error(None).await;
        let ok_res = provider_with_error
            .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
            .await;
        assert!(ok_res.is_ok());
    }
}
