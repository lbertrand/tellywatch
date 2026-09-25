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
        match prefetcher
            .prefetch_top_popular(&*store, &*image_store, 200)
            .await
        {
            Ok(outcome) => {
                info!(
                    "Background TMDB prefetch worker completed: enriched={}, skipped={}, throttled={}",
                    outcome.shows_enriched, outcome.skipped, outcome.is_throttled
                );
            }
            Err(error) => {
                tracing::warn!("Background TMDB prefetch worker error: {error}");
            }
        }
    })
}
