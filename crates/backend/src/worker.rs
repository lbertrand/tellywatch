use std::sync::Arc;
use tracing::{debug, info};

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
                            debug!(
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
                            debug!(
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
                        debug!(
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

/// Spawns the background trending refresh worker that periodically updates SQLite trending cache.
pub fn spawn_trending_refresh_worker(
    trending_provider: Arc<engine::tmdb::TrendingProvider>,
    engine: Arc<engine::SqliteEngine>,
    interval: std::time::Duration,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let pool = match engine.pool().await {
            Some(p) => p,
            None => {
                tracing::warn!("Background trending refresher: SQLite pool uninitialized");
                return;
            }
        };

        loop {
            if let Some(key) = trending_provider.resolve_api_key().await {
                match trending_provider.refresh_trending_cache(&pool, &key).await {
                    Ok(count) => {
                        info!(
                            "Background TMDB trending refresh worker updated cache: {count} shows"
                        );
                    }
                    Err(error) => {
                        tracing::warn!("Background TMDB trending refresh worker error: {error}");
                    }
                }
            }
            tokio::time::sleep(interval).await;
        }
    })
}

pub mod coordinator;
pub use coordinator::*;

pub mod delta;

pub mod lanes;

pub mod telemetry;
pub use telemetry::*;
