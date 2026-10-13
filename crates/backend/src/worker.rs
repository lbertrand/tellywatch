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

/// Fetches the TMDB watch providers for the configured region and upserts them into the store.
/// Returns the number of providers synchronized.
pub async fn sync_tmdb_providers(
    config_store: &dyn engine::traits::ConfigStore,
    tmdb_provider: &dyn engine::traits::MetadataProvider,
    subscription_store: &dyn engine::traits::SubscriptionStore,
    api_key: &str,
) -> Result<usize, shared::models::EngineError> {
    let region = crate::routes::schedule::configured_region(config_store).await;
    let providers = tmdb_provider
        .fetch_available_providers(api_key, &region)
        .await?;
    let raw_variants: Vec<engine::pure::RawProviderVariant> = providers
        .into_iter()
        .map(|p| {
            engine::pure::RawProviderVariant::tmdb(
                p.provider_id.to_string(),
                p.provider_name,
                p.display_priority,
            )
        })
        .collect();
    let grouped = engine::pure::ProviderNormalizer::group_tmdb_providers(&raw_variants);
    let synced_count = subscription_store
        .upsert_grouped_providers(&grouped, &region)
        .await?;
    Ok(synced_count)
}

/// Spawns the background provider refresh that runs on startup when a TMDB key is configured.
pub fn spawn_provider_sync_worker<
    C: engine::traits::ConfigStore + 'static,
    M: engine::traits::MetadataProvider + 'static,
    S: engine::traits::SubscriptionStore + 'static,
>(
    config_store: Arc<C>,
    tmdb_provider: Arc<M>,
    subscription_store: Arc<S>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let api_key = match config_store.get_tmdb_api_key().await {
            Ok(Some(key)) if !key.trim().is_empty() => key,
            _ => return,
        };
        match sync_tmdb_providers(
            &*config_store,
            &*tmdb_provider,
            &*subscription_store,
            &api_key,
        )
        .await
        {
            Ok(count) => info!("Background TMDB provider sync completed: providers={count}"),
            Err(error) => tracing::warn!("Background TMDB provider sync error: {error}"),
        }
    })
}

/// Spawns decoupled background TMDB workers with independent enrichers for metadata and image caching.
pub fn spawn_decoupled_prefetch_workers<
    M: engine::traits::CatalogEnricher + 'static,
    P: engine::traits::CatalogEnricher + 'static,
    E: engine::traits::CatalogStore + 'static,
    I: engine::traits::ImageCacheStore + 'static,
>(
    meta_prefetcher: Arc<M>,
    img_prefetcher: Arc<P>,
    store: Arc<E>,
    image_store: Arc<I>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let meta_store = store.clone();
        let is_metadata_done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let meta_done_clone = is_metadata_done.clone();
        let metadata_task = tokio::spawn(async move {
            loop {
                let batch_start = tokio::time::Instant::now();
                match meta_prefetcher.prefetch_metadata(&*meta_store, 200).await {
                    Ok(outcome) => {
                        let elapsed = batch_start.elapsed();
                        if outcome.shows_enriched > 0 || outcome.skipped > 0 {
                            info!(
                                "Background TMDB metadata worker completed batch in {:.1}s: enriched={}, skipped={}, throttled={}",
                                elapsed.as_secs_f32(),
                                outcome.shows_enriched,
                                outcome.skipped,
                                outcome.is_throttled
                            );
                        }
                        if outcome.is_throttled {
                            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                        } else if outcome.shows_enriched == 0 && outcome.skipped == 0 {
                            info!("Background TMDB metadata worker: all catalog shows enriched with metadata. Worker idling.");
                            meta_done_clone.store(true, std::sync::atomic::Ordering::SeqCst);
                            break;
                        } else {
                            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        }
                    }
                    Err(error) => {
                        tracing::warn!("Background TMDB metadata worker error: {error}");
                        meta_done_clone.store(true, std::sync::atomic::Ordering::SeqCst);
                        break;
                    }
                }
            }
        });

        let img_store = store.clone();
        let img_cache = image_store.clone();
        let image_task = tokio::spawn(async move {
            loop {
                let batch_start = tokio::time::Instant::now();
                match img_prefetcher
                    .cache_remote_images(&*img_store, &*img_cache, 100)
                    .await
                {
                    Ok(outcome) => {
                        let elapsed = batch_start.elapsed();
                        if outcome.shows_enriched > 0 || outcome.skipped > 0 {
                            info!(
                                "Background TMDB image cache worker completed batch in {:.1}s: cached={}, skipped={}, throttled={}",
                                elapsed.as_secs_f32(),
                                outcome.shows_enriched,
                                outcome.skipped,
                                outcome.is_throttled
                            );
                        }
                        if outcome.is_throttled {
                            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                        } else if outcome.shows_enriched == 0 && outcome.skipped == 0 {
                            if is_metadata_done.load(std::sync::atomic::Ordering::SeqCst) {
                                info!("Background TMDB image cache worker: all catalog show images cached. Worker idling.");
                                break;
                            }
                            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                        } else {
                            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        }
                    }
                    Err(error) => {
                        tracing::warn!("Background TMDB image cache worker error: {error}");
                        break;
                    }
                }
            }
        });

        let _ = tokio::join!(metadata_task, image_task);
    })
}

/// Spawns background TMDB workers sharing a single enricher (backward-compatible delegate).
pub fn spawn_tmdb_prefetch_worker<
    P: engine::traits::CatalogEnricher + 'static,
    E: engine::traits::CatalogStore + 'static,
    I: engine::traits::ImageCacheStore + 'static,
>(
    prefetcher: Arc<P>,
    store: Arc<E>,
    image_store: Arc<I>,
) -> tokio::task::JoinHandle<()> {
    spawn_decoupled_prefetch_workers(prefetcher.clone(), prefetcher, store, image_store)
}

/// Spawns background Episode prefetch worker with bounded batch cycle loop.
pub fn spawn_episode_prefetch_worker<W: engine::traits::WatchlistStore + 'static>(
    prefetcher: Arc<engine::tmdb::episodes::EpisodePrefetcher>,
    store: Arc<W>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match prefetcher.run_batch_cycle(&*store, 50).await {
                Ok(outcome) => {
                    if outcome.shows_processed > 0 {
                        info!(
                            "Background TMDB episode prefetch worker: processed={}, stored={}, unavailable={}, skipped={}",
                            outcome.shows_processed,
                            outcome.episodes_stored,
                            outcome.unavailable,
                            outcome.skipped
                        );
                    }
                    if outcome.shows_processed == 0 && outcome.skipped == 0 {
                        // All catalog shows up-to-date; idle for 10 seconds before polling
                        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    } else {
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    }
                }
                Err(error) => {
                    tracing::warn!("Background TMDB episode prefetch worker error: {error}");
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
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
        async fn prefetch_metadata(
            &self,
            _store: &dyn CatalogStore,
            _limit: usize,
        ) -> Result<PrefetchOutcome, EngineError> {
            Err(EngineError::DatabaseError("prefetch failure".to_string()))
        }

        async fn cache_remote_images(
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
    async fn seeder_worker_logs_success_outcome() {
        let seeder = Arc::new(MockTmdbSeeder::new());
        let store = Arc::new(MockCatalogStore::new());
        let handle = spawn_tmdb_seeder_worker(seeder, store);
        assert!(handle.await.is_ok());
    }

    #[tokio::test]
    async fn provider_sync_worker_returns_early_when_no_api_key() {
        let config_store = Arc::new(engine::config::MockConfigStore::new());
        let tmdb_adapter = Arc::new(engine::shell::TmdbScheduleAdapter::new());
        let subscription_store = Arc::new(engine::MockSubscriptionStore::new());
        let handle = spawn_provider_sync_worker(config_store, tmdb_adapter, subscription_store);
        assert!(handle.await.is_ok());
    }

    struct FailingMetadataProvider;
    #[async_trait]
    impl engine::traits::MetadataProvider for FailingMetadataProvider {
        async fn fetch_streaming_schedule(
            &self,
            _api_key: &str,
            _providers: &[String],
        ) -> Result<Vec<shared::models::ScheduleItem>, EngineError> {
            Ok(Vec::new())
        }

        async fn fetch_available_providers(
            &self,
            _api_key: &str,
            _region: &str,
        ) -> Result<Vec<engine::shell::TmdbWatchProvider>, EngineError> {
            Err(EngineError::ConnectionFailed("sync failure".to_string()))
        }
    }

    #[tokio::test]
    async fn provider_sync_worker_logs_warn_on_error() {
        let config_store = Arc::new(engine::config::MockConfigStore::with_key("valid_key"));
        let tmdb_provider = Arc::new(FailingMetadataProvider);
        let subscription_store = Arc::new(engine::MockSubscriptionStore::new());
        let handle = spawn_provider_sync_worker(config_store, tmdb_provider, subscription_store);
        assert!(handle.await.is_ok());
    }

    #[tokio::test]
    async fn provider_sync_worker_logs_info_on_success() {
        let config_store = Arc::new(engine::config::MockConfigStore::with_key("valid_key"));
        let tmdb_adapter = Arc::new(engine::shell::TmdbScheduleAdapter::new());
        let subscription_store = Arc::new(engine::MockSubscriptionStore::new());
        let handle = spawn_provider_sync_worker(config_store, tmdb_adapter, subscription_store);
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

    #[tokio::test]
    async fn decoupled_prefetch_workers_execute_with_independent_enrichers() {
        let meta_enricher = Arc::new(FailingEnricher);
        let img_enricher = Arc::new(FailingEnricher);
        let store = Arc::new(MockCatalogStore::new());
        let image_store = Arc::new(MockImageStore::new());
        let handle =
            spawn_decoupled_prefetch_workers(meta_enricher, img_enricher, store, image_store);
        assert!(handle.await.is_ok());
    }

    #[tokio::test]
    async fn episode_prefetch_worker_spawns_and_executes() {
        let prefetcher = Arc::new(engine::tmdb::episodes::EpisodePrefetcher::new());
        let store = Arc::new(engine::MockWatchlistStore::new());
        let handle = spawn_episode_prefetch_worker(prefetcher, store);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        handle.abort();
    }
}
