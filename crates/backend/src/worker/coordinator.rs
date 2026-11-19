use std::sync::Arc;
use std::time::Duration;

use engine::traits::{CatalogStore, RichShowHydrator, ShowDetailStore, TmdbChangesProvider};
use shared::models::{EngineError, WorkerStatus};

use super::delta::run_delta_sweeper_with_queue;
pub use super::delta::{calculate_24h_date_window, sweep_delta_changes};
use super::pool::{execute_hydration, run_summary_logger, run_worker_pool};
use super::telemetry::CoordinatorTelemetry;

/// Outcome of a single coordinator execution cycle.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum CycleOutcome {
    Priority(String),
    Delta(String),
    BackgroundSweep(usize),
    Idle,
    TransientFailure {
        show_id: String,
        error: String,
        backoff_ms: u64,
    },
}

/// Priority Worker Coordinator managing:
/// - Priority Channel & TMDB Queue (user interactions at 100, delta updates at 10)
/// - Background Catalog sweep fallback
#[derive(Clone)]
pub struct WorkerCoordinator {
    detail_store: Arc<dyn ShowDetailStore>,
    catalog_store: Arc<dyn CatalogStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    changes_provider: Arc<dyn TmdbChangesProvider>,
    priority_rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<String>>>,
    queue_store: Option<Arc<dyn engine::QueueStore>>,
    watchlist_store: Option<Arc<dyn engine::traits::WatchlistStore>>,
    telemetry: Arc<CoordinatorTelemetry>,
    current_backoff: Duration,
    initial_backoff: Duration,
    max_backoff: Duration,
    consecutive_failures: u32,
    worker_concurrency: usize,
    summary_interval: Duration,
    delta_sweep_interval: Duration,
    delta_sweeper_enabled: bool,
    pause_lock: Arc<tokio::sync::RwLock<()>>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
}

impl WorkerCoordinator {
    pub fn new(
        detail_store: Arc<dyn ShowDetailStore>,
        catalog_store: Arc<dyn CatalogStore>,
        hydrator: Arc<dyn RichShowHydrator>,
        priority_rx: tokio::sync::mpsc::Receiver<String>,
    ) -> Self {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        Self {
            detail_store,
            catalog_store,
            hydrator,
            changes_provider: Arc::new(engine::tmdb::changes::TmdbChangesClient::new()),
            priority_rx: Arc::new(tokio::sync::Mutex::new(priority_rx)),
            queue_store: None,
            watchlist_store: None,
            telemetry: Arc::new(CoordinatorTelemetry::new()),
            current_backoff: Duration::from_millis(50),
            initial_backoff: Duration::from_millis(50),
            max_backoff: Duration::from_secs(30),
            consecutive_failures: 0,
            worker_concurrency: 16,
            summary_interval: Duration::from_secs(60),
            delta_sweep_interval: Duration::from_secs(24 * 60 * 60),
            delta_sweeper_enabled: true,
            pause_lock: Arc::new(tokio::sync::RwLock::new(())),
            shutdown_tx,
            shutdown_rx,
        }
    }

    pub fn with_delta_sweeper_enabled(mut self, enabled: bool) -> Self {
        self.delta_sweeper_enabled = enabled;
        self
    }

    pub fn with_worker_concurrency(mut self, concurrency: usize) -> Self {
        self.worker_concurrency = concurrency.clamp(1, 16);
        self
    }

    pub fn worker_concurrency(&self) -> usize {
        self.worker_concurrency
    }

    pub fn with_queue_store(mut self, queue_store: Arc<dyn engine::QueueStore>) -> Self {
        self.queue_store = Some(queue_store);
        self
    }

    pub fn with_watchlist_store(
        mut self,
        watchlist_store: Arc<dyn engine::traits::WatchlistStore>,
    ) -> Self {
        self.watchlist_store = Some(watchlist_store);
        self
    }

    pub fn with_backoff(mut self, initial: Duration, max: Duration) -> Self {
        self.initial_backoff = initial;
        self.current_backoff = initial;
        self.max_backoff = max;
        self
    }

    pub fn with_summary_interval(mut self, interval: Duration) -> Self {
        self.summary_interval = interval;
        self
    }

    pub fn with_changes_provider(mut self, provider: Arc<dyn TmdbChangesProvider>) -> Self {
        self.changes_provider = provider;
        self
    }

    pub fn with_changes_client(mut self, client: engine::tmdb::changes::TmdbChangesClient) -> Self {
        self.changes_provider = Arc::new(client);
        self
    }

    pub fn with_delta_sweep_interval(mut self, interval: Duration) -> Self {
        self.delta_sweep_interval = interval;
        self
    }

    pub fn delta_sweep_interval(&self) -> Duration {
        self.delta_sweep_interval
    }

    pub async fn run_delta_sweeper(&self) -> Result<Vec<String>, EngineError> {
        super::delta::sweep_delta_changes_full(
            &*self.detail_store,
            &*self.changes_provider,
            self.queue_store.as_deref(),
            self.watchlist_store.as_deref(),
        )
        .await
    }

    pub fn telemetry(&self) -> Arc<CoordinatorTelemetry> {
        self.telemetry.clone()
    }

    pub fn get_telemetry(&self) -> Vec<WorkerStatus> {
        self.telemetry.get_telemetry()
    }

    pub fn default_telemetry() -> Vec<WorkerStatus> {
        vec![WorkerStatus {
            name: "Catalog Data".to_string(),
            state: "idle".to_string(),
            processed_count: 0,
            error_count: 0,
            is_throttled: false,
        }]
    }

    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
    }

    pub fn shutdown_receiver(&self) -> tokio::sync::watch::Receiver<bool> {
        self.shutdown_rx.clone()
    }

    /// Acquires an exclusive write lock on the worker pause gate so active DB workers
    /// finish their in-flight step and pause before an atomic SQLite pool hot-swap.
    pub async fn pause_for_db_swap(&self) -> tokio::sync::OwnedRwLockWriteGuard<()> {
        self.pause_lock.clone().write_owned().await
    }

    /// Executes a single priority-ordered coordination cycle.
    pub async fn run_cycle(&mut self) -> Result<CycleOutcome, EngineError> {
        // 0. Drain persistent TMDB job queue first if available
        let queued_job = if let Some(ref q) = self.queue_store {
            q.claim_tmdb_jobs(1, 120)
                .await
                .ok()
                .and_then(|jobs| jobs.into_iter().next())
        } else {
            None
        };

        if let Some(job) = queued_job {
            let is_priority = job.priority >= 100;
            let outcome = self.process_hydrate_show(&job.show_id, is_priority).await;
            if let Some(ref q) = self.queue_store {
                match &outcome {
                    Ok(CycleOutcome::Priority(_)) | Ok(CycleOutcome::Delta(_)) => {
                        let _ = q.complete_tmdb_job(job.id).await;
                    }
                    _ => {
                        let _ = q
                            .fail_tmdb_job(job.id, Some(self.current_backoff.as_secs().max(5)))
                            .await;
                    }
                }
            }
            return outcome;
        }

        // 1. Drain Priority Channel ahead of background queues
        let maybe_show = if let Ok(mut rx) = self.priority_rx.try_lock() {
            rx.try_recv().ok()
        } else {
            None
        };
        if let Some(show_id) = maybe_show {
            return self.process_hydrate_show(&show_id, true).await;
        }

        // If queue_store is active, all hydration is handled by tmdb_jobs above.
        // Disconnect legacy full-table scans on shows (needs_update and get_shows_needing_hydration).
        if self.queue_store.is_some() {
            self.telemetry.catalog.set_state("idle");
            return Ok(CycleOutcome::Idle);
        }

        // 2. Delta Re-hydration fallback (when queue_store is None)
        let delta_shows = self.detail_store.get_shows_needing_update(1).await?;
        if let Some(show_id) = delta_shows.into_iter().next() {
            let res = self.process_hydrate_show(&show_id, false).await;
            if res.is_ok() {
                let _ = self.detail_store.mark_show_unavailable(&show_id).await;
            }
            return res;
        }

        // 3. Background Catalog sweep (fallback when queue is drained)
        self.telemetry.catalog.set_state("active");
        let shows = self
            .catalog_store
            .get_shows_needing_hydration(self.worker_concurrency)
            .await?;
        if !shows.is_empty() {
            let mut enriched_count = 0;
            for show in shows {
                match execute_hydration(
                    &show.id,
                    &*self.detail_store,
                    &*self.hydrator,
                    &mut self.current_backoff,
                    &mut self.consecutive_failures,
                    self.initial_backoff,
                    self.max_backoff,
                )
                .await
                {
                    Ok(Some(_)) => {
                        enriched_count += 1;
                        self.telemetry.catalog.record_processed(1);
                        self.telemetry.catalog.set_throttled(false);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        self.telemetry.catalog.record_error();
                        let err_str = e.to_string();
                        if err_str.contains("401")
                            || err_str.to_lowercase().contains("unauthorized")
                        {
                            tracing::error!(
                                "TMDB API returned 401 Unauthorized for catalog show {}: please check your TMDB API key in settings or configuration",
                                show.id
                            );
                        } else if err_str.contains("429")
                            || err_str.to_lowercase().contains("throttl")
                        {
                            self.telemetry.catalog.set_throttled(true);
                            tracing::warn!("Worker coordinator throttled; backing off");
                        } else {
                            tracing::warn!(
                                "Worker coordinator catalog sweep error for {}: {e}",
                                show.id
                            );
                        }
                        return Err(e);
                    }
                }
            }
            if enriched_count > 0 {
                return Ok(CycleOutcome::BackgroundSweep(enriched_count));
            }
        }
        self.telemetry.catalog.set_state("idle");

        Ok(CycleOutcome::Idle)
    }

    async fn process_hydrate_show(
        &mut self,
        show_id: &str,
        is_priority: bool,
    ) -> Result<CycleOutcome, EngineError> {
        self.telemetry.catalog.set_state("active");
        match execute_hydration(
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
                self.telemetry.catalog.record_processed(1);
                self.telemetry.catalog.set_state("idle");
                tracing::debug!("Worker coordinator processed show: {show_id}");
                if is_priority {
                    Ok(CycleOutcome::Priority(show_id.to_string()))
                } else {
                    Ok(CycleOutcome::Delta(show_id.to_string()))
                }
            }
            Err(error) => {
                self.telemetry.catalog.record_error();
                tracing::warn!("Worker coordinator hydration error for {show_id}: {error}");
                let backoff_ms = self.current_backoff.as_millis() as u64;
                Ok(CycleOutcome::TransientFailure {
                    show_id: show_id.to_string(),
                    error: error.to_string(),
                    backoff_ms,
                })
            }
        }
    }

    /// Runs the coordinator loop continuously until cancelled.
    pub async fn run_loop(&mut self) {
        let workers = run_worker_pool(
            self.priority_rx.clone(),
            self.detail_store.clone(),
            self.catalog_store.clone(),
            self.hydrator.clone(),
            self.queue_store.clone(),
            self.telemetry.clone(),
            self.worker_concurrency,
            self.initial_backoff,
            self.max_backoff,
            self.pause_lock.clone(),
            self.shutdown_rx.clone(),
        );
        let summary = run_summary_logger(
            self.catalog_store.clone(),
            self.queue_store.clone(),
            self.telemetry.clone(),
            self.summary_interval,
            self.pause_lock.clone(),
            self.shutdown_rx.clone(),
        );
        let sweeper = async {
            if self.delta_sweeper_enabled {
                run_delta_sweeper_with_queue(
                    self.detail_store.clone(),
                    self.changes_provider.clone(),
                    self.queue_store.clone(),
                    self.watchlist_store.clone(),
                    self.delta_sweep_interval,
                    self.shutdown_rx.clone(),
                )
                .await;
            }
        };

        tokio::join!(workers, summary, sweeper);
    }

    /// Spawns the coordinator loop as a background Tokio task.
    pub fn spawn(mut self) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            self.run_loop().await;
        })
    }
}

/// Spawns the Priority Worker Coordinator.
pub fn spawn_worker_coordinator(coordinator: WorkerCoordinator) -> tokio::task::JoinHandle<()> {
    coordinator.spawn()
}

#[cfg(test)]
#[path = "coordinator_tests.rs"]
mod tests;
