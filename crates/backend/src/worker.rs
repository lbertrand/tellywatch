use std::sync::Arc;
use tracing::info;

/// Spawns the background TMDB cumulative snapshot seeder worker.
pub fn spawn_tmdb_seeder_worker<
    S: engine::traits::TmdbSeeder + 'static,
    E: engine::traits::CatalogStore + 'static,
>(
    seeder: Arc<S>,
    store: Arc<E>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        match seeder.sync_catalog(&*store, false).await {
            Ok(outcome) => {
                info!("Background TMDB catalog seeder completed with outcome: {outcome:?}");
            }
            Err(error) => {
                tracing::warn!("Background TMDB catalog seeder error: {error}");
            }
        }
    })
}

/// Spawns the background TMDB prefetch worker for top popular shows and local poster caching.
pub fn spawn_tmdb_prefetch_worker<
    P: engine::traits::CatalogEnricher + 'static,
    E: engine::traits::CatalogStore + 'static,
    I: engine::traits::ImageCacheStore + 'static,
>(
    prefetcher: Arc<P>,
    store: Arc<E>,
    image_store: Arc<I>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match prefetcher
                .prefetch_top_popular(&*store, &*image_store, 200)
                .await
            {
                Ok(outcome) => {
                    info!(
                        "Background TMDB prefetch worker completed batch: enriched={}, skipped={}, throttled={}",
                        outcome.shows_enriched, outcome.skipped, outcome.is_throttled
                    );
                    if outcome.is_throttled {
                        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                    } else if outcome.shows_enriched == 0 && outcome.skipped == 0 {
                        info!("Background TMDB prefetch worker: all catalog shows enriched (0 unhydrated shows remain). Worker idling.");
                        break;
                    } else {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                }
                Err(error) => {
                    tracing::warn!("Background TMDB prefetch worker error: {error}");
                    break;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use engine::cache::MockImageStore;
    use engine::traits::{CatalogEnricher, CatalogStore, ImageCacheStore};
    use engine::{MockCatalogStore, MockTmdbSeeder};
    use shared::models::{EngineError, PrefetchOutcome};

    struct FailingEnricher;

    #[async_trait]
    impl CatalogEnricher for FailingEnricher {
        async fn prefetch_top_popular(
            &self,
            _store: &dyn CatalogStore,
            _image_store: &dyn ImageCacheStore,
            _limit: usize,
        ) -> Result<PrefetchOutcome, EngineError> {
            Err(EngineError::DatabaseError("prefetch failure".to_string()))
        }

        async fn enrich_query(
            &self,
            _query: &str,
            _store: std::sync::Arc<dyn CatalogStore>,
            _image_store: std::sync::Arc<dyn ImageCacheStore>,
        ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn seeder_worker_logs_error_on_sync_failure() {
        let seeder = Arc::new(
            MockTmdbSeeder::new()
                .with_engine_error(EngineError::DatabaseError("seed error".to_string())),
        );
        let store = Arc::new(MockCatalogStore::new());
        let handle = spawn_tmdb_seeder_worker(seeder, store);
        assert!(handle.await.is_ok());
    }

    #[tokio::test]
    async fn prefetch_worker_logs_error_on_enrichment_failure() {
        let enricher = Arc::new(FailingEnricher);
        let store = Arc::new(MockCatalogStore::new());
        let image_store = Arc::new(MockImageStore::new());
        let handle = spawn_tmdb_prefetch_worker(enricher, store, image_store);
        assert!(handle.await.is_ok());
    }
}
