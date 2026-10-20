use std::sync::Arc;
use std::time::Duration;

use engine::traits::{
    CatalogEnricher, CatalogStore, ImageCacheStore, RichShowHydrator, ShowDetailStore,
};
use shared::models::EngineError;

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
