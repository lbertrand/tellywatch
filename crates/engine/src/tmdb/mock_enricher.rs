use async_trait::async_trait;
use shared::models::{EngineError, PrefetchOutcome, ShowSearchResult};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use crate::traits::{CatalogEnricher, CatalogStore, ImageCacheStore};

/// In-memory mock implementation of `CatalogEnricher` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockCatalogEnricher {
    calls: Arc<AtomicUsize>,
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

    /// Returns the number of prefetch invocations.
    pub fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl CatalogEnricher for MockCatalogEnricher {
    async fn prefetch_top_popular(
        &self,
        store: &dyn CatalogStore,
        image_store: &dyn ImageCacheStore,
        limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        self.calls.fetch_add(1, Ordering::SeqCst);

        if self.is_offline.load(Ordering::SeqCst) {
            return Ok(PrefetchOutcome {
                shows_enriched: 0,
                skipped: 0,
                is_throttled: false,
            });
        }

        let ids = store.get_unhydrated_popular_shows(limit).await?;
        let mut shows_enriched = 0;
        let mut skipped = 0;

        for id in ids {
            let filename = format!("{id}.jpg");
            if image_store.has_poster(&filename).await.unwrap_or(false) {
                skipped += 1;
                continue;
            }

            let dummy_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
            let local_url = image_store
                .save_poster_bytes(&filename, &dummy_bytes)
                .await?;
            store
                .update_show_metadata(&id, Some(&local_url), Some(2023), Some("Mock overview"))
                .await?;
            shows_enriched += 1;
        }

        Ok(PrefetchOutcome {
            shows_enriched,
            skipped,
            is_throttled: false,
        })
    }

    async fn prefetch_metadata(
        &self,
        store: &dyn CatalogStore,
        limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.is_offline.load(Ordering::SeqCst) {
            return Ok(PrefetchOutcome::default());
        }

        let shows = store.get_shows_needing_metadata(limit).await?;
        let mut shows_enriched = 0;
        let mut updates = Vec::new();
        for show in shows {
            updates.push(crate::traits::ShowMetadataUpdate {
                id: show.id.clone(),
                poster_url: Some(format!("https://image.tmdb.org/t/p/w500/{}.jpg", show.id)),
                release_year: Some(2023),
                overview: Some("Mock overview".to_string()),
                poster_cached: Some(false),
            });
            shows_enriched += 1;
        }
        if !updates.is_empty() {
            store.update_shows_metadata_batch(&updates).await?;
        }

        Ok(PrefetchOutcome {
            shows_enriched,
            skipped: 0,
            is_throttled: false,
        })
    }

    async fn cache_remote_images(
        &self,
        store: &dyn CatalogStore,
        image_store: &dyn ImageCacheStore,
        limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        if self.is_offline.load(Ordering::SeqCst) {
            return Ok(PrefetchOutcome::default());
        }

        let shows = store.get_shows_needing_image_cache(limit).await?;
        let mut shows_enriched = 0;
        let mut cached_ids = Vec::new();
        for show in shows {
            let filename = format!("{}.jpg", show.id);
            let dummy_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
            let _ = image_store.save_poster_bytes(&filename, &dummy_bytes).await;
            cached_ids.push(show.id);
            shows_enriched += 1;
        }
        if !cached_ids.is_empty() {
            store.mark_posters_cached(&cached_ids).await?;
        }

        Ok(PrefetchOutcome {
            shows_enriched,
            skipped: 0,
            is_throttled: false,
        })
    }

    async fn enrich_query(
        &self,
        query: &str,
        store: Arc<dyn CatalogStore>,
        image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let mut results = store.search_shows(query).await?;
        for show in &mut results {
            let filename = format!("{}.jpg", show.id);
            if let Ok(true) = image_store.has_poster(&filename).await {
                show.poster_url = Some(format!("/api/v1/images/posters/{filename}"));
            } else if !self.is_offline.load(Ordering::SeqCst) {
                let dummy_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
                let store = store.clone();
                let image_store = image_store.clone();
                let show_id = show.id.clone();
                let release_year = show.release_year;
                let overview = show.overview.clone();
                tokio::spawn(async move {
                    if let Ok(local_url) =
                        image_store.save_poster_bytes(&filename, &dummy_bytes).await
                    {
                        let _ = store
                            .update_show_metadata(
                                &show_id,
                                Some(&local_url),
                                release_year,
                                overview.as_deref(),
                            )
                            .await;
                    }
                });
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::mock_image_store::MockImageStore;
    use crate::mock::MockCatalogStore;

    #[tokio::test]
    async fn test_mock_catalog_enricher_online_and_offline() {
        let enricher = MockCatalogEnricher::new();
        let store = Arc::new(MockCatalogStore::new());
        let image_store = Arc::new(MockImageStore::new());

        store
            .upsert_shows(&[ShowSearchResult {
                id: "1".into(),
                title: "Test Show".into(),
                release_year: None,
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: None,
            }])
            .await
            .unwrap();

        assert_eq!(enricher.call_count(), 0);

        let outcome = enricher
            .prefetch_top_popular(&*store, &*image_store, 10)
            .await
            .unwrap();
        assert_eq!(outcome.shows_enriched, 1);
        assert_eq!(enricher.call_count(), 1);

        // Offline mode
        let offline_enricher = MockCatalogEnricher::new().with_offline(true);
        let outcome_offline = offline_enricher
            .prefetch_top_popular(&*store, &*image_store, 10)
            .await
            .unwrap();
        assert_eq!(outcome_offline.shows_enriched, 0);
        assert_eq!(offline_enricher.call_count(), 1);

        // Pre-cache poster to verify immediate local URL assignment
        image_store
            .save_poster_bytes("1.jpg", &[0xFF, 0xD8, 0xFF, 0xE0])
            .await
            .unwrap();

        // Enrich query
        let enriched_query = enricher
            .enrich_query("Test", store.clone(), image_store.clone())
            .await
            .unwrap();
        assert_eq!(enriched_query.len(), 1);
        assert_eq!(
            enriched_query[0].poster_url.as_deref(),
            Some("/api/v1/images/posters/1.jpg")
        );
    }
}
