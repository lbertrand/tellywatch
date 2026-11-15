use async_trait::async_trait;
use shared::models::{EngineError, ShowSearchResult};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::traits::{CatalogEnricher, CatalogStore};

/// In-memory mock implementation of `CatalogEnricher` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockCatalogEnricher {
    is_offline: Arc<AtomicBool>,
}

impl MockCatalogEnricher {
    /// Creates a new `MockCatalogEnricher`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets offline simulation flag.
    pub fn with_offline(self, offline: bool) -> Self {
        self.is_offline.store(offline, Ordering::SeqCst);
        self
    }
}

#[async_trait]
impl CatalogEnricher for MockCatalogEnricher {
    async fn enrich_query(
        &self,
        query: &str,
        store: Arc<dyn CatalogStore>,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let mut results = store.search_shows(query).await?;
        for show in &mut results {
            if show.poster_url.is_none() && !self.is_offline.load(Ordering::SeqCst) {
                show.poster_url = Some(format!("https://image.tmdb.org/t/p/w500/{}.jpg", show.id));
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockCatalogStore;

    #[tokio::test]
    async fn test_mock_catalog_enricher_online_and_offline() {
        let enricher = MockCatalogEnricher::new();
        let store = Arc::new(MockCatalogStore::new());

        store
            .upsert_shows(&[ShowSearchResult {
                id: "1".into(),
                title: "Test Show".into(),
                release_year: None,
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            }])
            .await
            .unwrap();

        let enriched_query = enricher.enrich_query("Test", store.clone()).await.unwrap();
        assert_eq!(enriched_query.len(), 1);
        assert_eq!(
            enriched_query[0].poster_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/1.jpg")
        );

        let offline_enricher = MockCatalogEnricher::new().with_offline(true);
        let offline_query = offline_enricher.enrich_query("Test", store).await.unwrap();
        assert_eq!(offline_query.len(), 1);
        assert_eq!(offline_query[0].poster_url, None);
    }
}
