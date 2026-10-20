use std::sync::Arc;
use std::time::Duration;
use tracing::info;

use engine::traits::{
    CatalogEnricher, CatalogStore, ImageCacheStore, RichShowHydrator, ShowDetailStore,
};
use shared::models::EngineError;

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

/// Outcome of a single coordinator execution cycle across the 3 lanes.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum CycleOutcome {
    Lane1Priority(String),
    Lane1Delta(String),
    Lane2BackgroundSweep(usize),
    Lane3ImageCache(usize),
    Idle,
    TransientFailure {
        show_id: String,
        error: String,
        backoff_ms: u64,
    },
}

/// 3-Lane Priority Worker Coordinator managing:
/// - Lane 1: Priority Channel & Delta re-hydration (needs_update = 1)
/// - Lane 2: Background Catalog sweep (metadata prefetch)
/// - Lane 3: Image Cache
pub struct WorkerCoordinator {
    detail_store: Arc<dyn ShowDetailStore>,
    catalog_store: Arc<dyn CatalogStore>,
    image_store: Arc<dyn ImageCacheStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    enricher: Arc<dyn CatalogEnricher>,
    priority_rx: tokio::sync::mpsc::Receiver<String>,
    current_backoff: Duration,
    initial_backoff: Duration,
    max_backoff: Duration,
    consecutive_failures: u32,
    lane2_concurrency: usize,
    lane3_concurrency: usize,
}

impl WorkerCoordinator {
    pub fn new(
        detail_store: Arc<dyn ShowDetailStore>,
        catalog_store: Arc<dyn CatalogStore>,
        image_store: Arc<dyn ImageCacheStore>,
        hydrator: Arc<dyn RichShowHydrator>,
        enricher: Arc<dyn CatalogEnricher>,
        priority_rx: tokio::sync::mpsc::Receiver<String>,
    ) -> Self {
        Self {
            detail_store,
            catalog_store,
            image_store,
            hydrator,
            enricher,
            priority_rx,
            current_backoff: Duration::from_millis(50),
            initial_backoff: Duration::from_millis(50),
            max_backoff: Duration::from_secs(30),
            consecutive_failures: 0,
            lane2_concurrency: 8,
            lane3_concurrency: 4,
        }
    }

    pub fn with_lane_concurrency(mut self, lane2: usize, lane3: usize) -> Self {
        self.lane2_concurrency = lane2.clamp(1, 8);
        self.lane3_concurrency = lane3.clamp(1, 4);
        self
    }

    pub fn lane2_concurrency(&self) -> usize {
        self.lane2_concurrency
    }

    pub fn lane3_concurrency(&self) -> usize {
        self.lane3_concurrency
    }

    pub fn with_backoff(mut self, initial: Duration, max: Duration) -> Self {
        self.initial_backoff = initial;
        self.current_backoff = initial;
        self.max_backoff = max;
        self
    }

    /// Executes a single priority-ordered coordination cycle.
    /// Priority order:
    /// 1. Lane 1 Priority Channel
    /// 2. Lane 1 Delta Re-hydration (shows with needs_update = 1)
    /// 3. Lane 2 Background Catalog sweep
    /// 4. Lane 3 Image Cache
    pub async fn run_cycle(&mut self) -> Result<CycleOutcome, EngineError> {
        // 1. Drain Lane 1 Priority Channel ahead of background queues
        if let Ok(show_id) = self.priority_rx.try_recv() {
            return self.process_hydrate_show(&show_id, true).await;
        }

        // 2. Lane 1 Delta Re-hydration
        let delta_shows = self.detail_store.get_shows_needing_update(1).await?;
        if let Some(show_id) = delta_shows.into_iter().next() {
            return self.process_hydrate_show(&show_id, false).await;
        }

        // 3. Lane 2 Background Catalog sweep
        let sweep = self
            .enricher
            .prefetch_metadata(&*self.catalog_store, self.lane2_concurrency)
            .await?;
        if sweep.shows_enriched > 0 {
            return Ok(CycleOutcome::Lane2BackgroundSweep(sweep.shows_enriched));
        }

        // 4. Lane 3 Image Cache
        let img_sweep = self
            .enricher
            .cache_remote_images(
                &*self.catalog_store,
                &*self.image_store,
                self.lane3_concurrency,
            )
            .await?;
        if img_sweep.shows_enriched > 0 {
            return Ok(CycleOutcome::Lane3ImageCache(img_sweep.shows_enriched));
        }

        Ok(CycleOutcome::Idle)
    }

    async fn execute_hydration(
        show_id: &str,
        detail_store: &dyn ShowDetailStore,
        hydrator: &dyn RichShowHydrator,
        current_backoff: &mut Duration,
        consecutive_failures: &mut u32,
        initial_backoff: Duration,
        max_backoff: Duration,
    ) -> Result<Option<String>, EngineError> {
        match hydrator.fetch_unified_show_detail(show_id).await {
            Ok(outcome) => {
                if let Some(detail) = outcome.detail() {
                    let (seasons, episodes) = match &outcome {
                        engine::tmdb::details::RichHydrationOutcome::Hydrated(p) => {
                            (&p.seasons[..], &p.episodes[..])
                        }
                        _ => (&[][..], &[][..]),
                    };
                    detail_store
                        .upsert_rich_show_detail(detail, seasons, episodes)
                        .await?;
                }
                *consecutive_failures = 0;
                *current_backoff = initial_backoff;
                Ok(Some(show_id.to_string()))
            }
            Err(error) => {
                let _ = detail_store.record_last_attempted(show_id).await;
                *consecutive_failures += 1;
                let multiplier = 2u32.saturating_pow((*consecutive_failures).min(6));
                *current_backoff = (initial_backoff * multiplier).min(max_backoff);
                Err(error)
            }
        }
    }

    async fn process_hydrate_show(
        &mut self,
        show_id: &str,
        is_priority: bool,
    ) -> Result<CycleOutcome, EngineError> {
        match Self::execute_hydration(
            show_id,
            &*self.detail_store,
            &*self.hydrator,
            &mut self.current_backoff,
            &mut self.consecutive_failures,
            self.initial_backoff,
            self.max_backoff,
        )
        .await
        {
            Ok(_) => {
                if is_priority {
                    Ok(CycleOutcome::Lane1Priority(show_id.to_string()))
                } else {
                    Ok(CycleOutcome::Lane1Delta(show_id.to_string()))
                }
            }
            Err(error) => {
                let backoff_ms = self.current_backoff.as_millis() as u64;
                Ok(CycleOutcome::TransientFailure {
                    show_id: show_id.to_string(),
                    error: error.to_string(),
                    backoff_ms,
                })
            }
        }
    }

    async fn run_lane1(
        priority_rx: &mut tokio::sync::mpsc::Receiver<String>,
        detail_store: Arc<dyn ShowDetailStore>,
        hydrator: Arc<dyn RichShowHydrator>,
        initial_backoff: Duration,
        max_backoff: Duration,
    ) {
        let mut current_backoff = initial_backoff;
        let mut consecutive_failures = 0u32;
        loop {
            // Check priority channel
            if let Ok(show_id) = priority_rx.try_recv() {
                let _ = Self::execute_hydration(
                    &show_id,
                    &*detail_store,
                    &*hydrator,
                    &mut current_backoff,
                    &mut consecutive_failures,
                    initial_backoff,
                    max_backoff,
                )
                .await;
                continue;
            }

            // Check delta queue
            if let Ok(delta_shows) = detail_store.get_shows_needing_update(1).await {
                if let Some(show_id) = delta_shows.into_iter().next() {
                    let _ = Self::execute_hydration(
                        &show_id,
                        &*detail_store,
                        &*hydrator,
                        &mut current_backoff,
                        &mut consecutive_failures,
                        initial_backoff,
                        max_backoff,
                    )
                    .await;
                    continue;
                }
            }

            // Await incoming priority dispatch or sleep
            tokio::select! {
                maybe_show = priority_rx.recv() => {
                    match maybe_show {
                        Some(show_id) => {
                            let _ = Self::execute_hydration(
                                &show_id,
                                &*detail_store,
                                &*hydrator,
                                &mut current_backoff,
                                &mut consecutive_failures,
                                initial_backoff,
                                max_backoff,
                            ).await;
                        }
                        None => break,
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
        }
    }

    async fn run_lane2(
        catalog_store: Arc<dyn CatalogStore>,
        enricher: Arc<dyn CatalogEnricher>,
        concurrency: usize,
    ) {
        loop {
            match enricher
                .prefetch_metadata(&*catalog_store, concurrency)
                .await
            {
                Ok(outcome) => {
                    if outcome.is_throttled {
                        tokio::time::sleep(Duration::from_secs(15)).await;
                    } else if outcome.shows_enriched > 0 {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    } else {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                }
                Err(e) => {
                    tracing::warn!("Lane 2 catalog sweep error: {e}");
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            }
        }
    }

    async fn run_lane3(
        catalog_store: Arc<dyn CatalogStore>,
        image_store: Arc<dyn ImageCacheStore>,
        enricher: Arc<dyn CatalogEnricher>,
        concurrency: usize,
    ) {
        loop {
            match enricher
                .cache_remote_images(&*catalog_store, &*image_store, concurrency)
                .await
            {
                Ok(outcome) => {
                    if outcome.is_throttled {
                        tokio::time::sleep(Duration::from_secs(15)).await;
                    } else if outcome.shows_enriched > 0 {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    } else {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                }
                Err(e) => {
                    tracing::warn!("Lane 3 image cache error: {e}");
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            }
        }
    }

    /// Runs the coordinator loop continuously until cancelled.
    pub async fn run_loop(&mut self) {
        let lane1 = Self::run_lane1(
            &mut self.priority_rx,
            self.detail_store.clone(),
            self.hydrator.clone(),
            self.initial_backoff,
            self.max_backoff,
        );
        let lane2 = Self::run_lane2(
            self.catalog_store.clone(),
            self.enricher.clone(),
            self.lane2_concurrency,
        );
        let lane3 = Self::run_lane3(
            self.catalog_store.clone(),
            self.image_store.clone(),
            self.enricher.clone(),
            self.lane3_concurrency,
        );

        tokio::join!(lane1, lane2, lane3);
    }

    /// Spawns the coordinator loop as a background Tokio task.
    pub fn spawn(mut self) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            self.run_loop().await;
        })
    }
}

/// Spawns the 3-Lane Priority Worker Coordinator.
pub fn spawn_worker_coordinator(coordinator: WorkerCoordinator) -> tokio::task::JoinHandle<()> {
    coordinator.spawn()
}
