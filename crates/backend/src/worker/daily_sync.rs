use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use engine::traits::{
    CatalogStore, ConfigStore, MetadataProvider, ShowDetailStore, SubscriptionStore,
    TmdbChangesProvider, TmdbSeeder, WatchlistStore,
};
use engine::{QueueStore, SqliteEngine, TrendingProvider};
use shared::models::{EngineError, SyncOutcome};

/// Unified coordinator trait for the 4-step daily background maintenance pipeline:
/// 0. TMDB Watch Provider synchronization for the configured region
/// 1. TMDB Daily Export catalog seeder
/// 2. TMDB Delta changes sweeper
/// 3. Trending UK shows cache refresh
#[async_trait]
pub trait DailySyncCoordinator: Send + Sync {
    /// Executes the full 4-step daily synchronization pipeline.
    async fn execute_sync(&self, force: bool) -> Result<SyncOutcome, EngineError>;

    /// Indicates whether a synchronization is actively executing.
    fn is_syncing(&self) -> bool;

    /// Triggers a manual sync, executing all 4 steps with `force = true`,
    /// and resets the 24-hour background timer to tick 24 hours from this trigger.
    async fn trigger_manual_sync(&self) -> Result<SyncOutcome, EngineError>;
}

pub struct ManualSyncCommand {
    pub force: bool,
    pub reply_tx: tokio::sync::oneshot::Sender<Result<SyncOutcome, EngineError>>,
}

struct SyncGuard(Arc<AtomicBool>);

impl Drop for SyncGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Unified daily synchronization service orchestrating:
/// - Full TMDB Cumulative Export snapshot seeding
/// - TMDB Delta changes sweeping (using the shared sync timestamp)
/// - Trending shows cache refreshing
#[derive(Clone)]
pub struct DailySyncService {
    seeder: Arc<dyn TmdbSeeder>,
    catalog_store: Arc<dyn CatalogStore>,
    detail_store: Arc<dyn ShowDetailStore>,
    changes_provider: Arc<dyn TmdbChangesProvider>,
    queue_store: Option<Arc<dyn QueueStore>>,
    watchlist_store: Option<Arc<dyn WatchlistStore>>,
    trending_provider: Arc<TrendingProvider>,
    config_store: Option<Arc<dyn ConfigStore>>,
    tmdb_provider: Option<Arc<dyn MetadataProvider>>,
    subscription_store: Option<Arc<dyn SubscriptionStore>>,
    epg_client: Option<Arc<engine::XmltvEpgClient>>,
    epg_store: Option<Arc<dyn engine::EpgStore>>,
    streaming_availability_client: Option<Arc<engine::StreamingAvailabilityClient>>,
    streaming_availability_store: Option<Arc<dyn engine::StreamingAvailabilityStore>>,
    schedule_provider: Option<Arc<dyn engine::traits::ScheduleProvider>>,
    schedule_store: Option<Arc<dyn engine::traits::ScheduleStore>>,
    tmdb_client: Option<Arc<engine::TmdbClient>>,
    watch_provider_cache: Option<Arc<dyn engine::WatchProviderCacheStore>>,
    backup_coordinator: Option<Arc<crate::worker::CloudBackupCoordinator>>,
    pub sqlite_engine: Arc<SqliteEngine>,
    pub is_syncing: Arc<AtomicBool>,
    trigger_tx: tokio::sync::mpsc::Sender<ManualSyncCommand>,
}

impl DailySyncService {
    pub fn new(
        seeder: Arc<dyn TmdbSeeder>,
        catalog_store: Arc<dyn CatalogStore>,
        detail_store: Arc<dyn ShowDetailStore>,
        changes_provider: Arc<dyn TmdbChangesProvider>,
        trending_provider: Arc<TrendingProvider>,
        sqlite_engine: Arc<SqliteEngine>,
    ) -> (Self, tokio::sync::mpsc::Receiver<ManualSyncCommand>) {
        let (trigger_tx, trigger_rx) = tokio::sync::mpsc::channel(16);
        (
            Self {
                seeder,
                catalog_store,
                detail_store,
                changes_provider,
                queue_store: None,
                watchlist_store: None,
                trending_provider,
                config_store: None,
                tmdb_provider: None,
                subscription_store: None,
                epg_client: None,
                epg_store: None,
                streaming_availability_client: None,
                streaming_availability_store: None,
                schedule_provider: None,
                schedule_store: None,
                tmdb_client: None,
                watch_provider_cache: None,
                backup_coordinator: None,
                sqlite_engine,
                is_syncing: Arc::new(AtomicBool::new(false)),
                trigger_tx,
            },
            trigger_rx,
        )
    }

    pub fn with_queue_store(mut self, queue: Arc<dyn QueueStore>) -> Self {
        self.queue_store = Some(queue);
        self
    }

    pub fn with_watchlist_store(mut self, watchlist: Arc<dyn WatchlistStore>) -> Self {
        self.watchlist_store = Some(watchlist);
        self
    }

    pub fn with_provider_sync(
        mut self,
        config_store: Arc<dyn ConfigStore>,
        tmdb_provider: Arc<dyn MetadataProvider>,
        subscription_store: Arc<dyn SubscriptionStore>,
    ) -> Self {
        self.config_store = Some(config_store);
        self.tmdb_provider = Some(tmdb_provider);
        self.subscription_store = Some(subscription_store);
        self
    }

    pub fn with_backup_coordinator(
        mut self,
        backup_coordinator: Arc<crate::worker::CloudBackupCoordinator>,
    ) -> Self {
        self.backup_coordinator = Some(backup_coordinator);
        self
    }

    pub fn with_epg_sync(
        mut self,
        epg_client: Arc<engine::XmltvEpgClient>,
        epg_store: Arc<dyn engine::EpgStore>,
    ) -> Self {
        self.epg_client = Some(epg_client);
        self.epg_store = Some(epg_store);
        self
    }

    pub fn with_streaming_availability_sync(
        mut self,
        streaming_availability_client: Arc<engine::StreamingAvailabilityClient>,
        streaming_availability_store: Arc<dyn engine::StreamingAvailabilityStore>,
    ) -> Self {
        self.streaming_availability_client = Some(streaming_availability_client);
        self.streaming_availability_store = Some(streaming_availability_store);
        self
    }

    pub fn with_schedule_sync(
        mut self,
        schedule_provider: Arc<dyn engine::traits::ScheduleProvider>,
        schedule_store: Arc<dyn engine::traits::ScheduleStore>,
    ) -> Self {
        self.schedule_provider = Some(schedule_provider);
        self.schedule_store = Some(schedule_store);
        self
    }

    pub fn with_season_watch_provider_sync(
        mut self,
        tmdb_client: Arc<engine::TmdbClient>,
        watch_provider_cache: Arc<dyn engine::WatchProviderCacheStore>,
    ) -> Self {
        self.tmdb_client = Some(tmdb_client);
        self.watch_provider_cache = Some(watch_provider_cache);
        self
    }

    pub fn is_syncing(&self) -> bool {
        self.is_syncing.load(Ordering::SeqCst)
    }

    /// Internal executor running the 4-step synchronization pipeline (Step 0 to Step 3).
    pub async fn run_sync_pipeline(&self, force: bool) -> Result<SyncOutcome, EngineError> {
        if self
            .is_syncing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(EngineError::Conflict(
                "Catalog synchronization already in progress".to_string(),
            ));
        }
        let _guard = SyncGuard(self.is_syncing.clone());

        // 0. Step 0: Sync TMDB Watch Providers for the configured region
        if let (Some(ref cfg), Some(ref provider), Some(ref sub_store)) = (
            &self.config_store,
            &self.tmdb_provider,
            &self.subscription_store,
        ) {
            if let Ok(Some(key)) = cfg.get_tmdb_api_key().await {
                let trimmed = key.trim();
                if !trimmed.is_empty() {
                    match crate::worker::sync_tmdb_providers(
                        &**cfg,
                        &**provider,
                        &**sub_store,
                        trimmed,
                    )
                    .await
                    {
                        Ok(count) => {
                            tracing::info!(
                                "Daily sync Step 0: Watch provider sync completed: {count} providers updated"
                            );
                        }
                        Err(e) => {
                            tracing::warn!("Daily sync Step 0: Watch provider sync error: {e}");
                        }
                    }
                }
            }
        }

        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let now_iso = engine::pure::daily_export::format_rfc3339(now_secs);

        // 0. Capture previous sync timestamp BEFORE running tasks
        let last_delta_sweep_secs = self
            .detail_store
            .get_last_delta_sweep_at()
            .await
            .ok()
            .flatten()
            .and_then(|ts| engine::pure::daily_export::parse_rfc3339_to_timestamp(&ts));
        let previous_sync_secs = match last_delta_sweep_secs {
            Some(ts) => Some(ts),
            None => self
                .catalog_store
                .get_catalog_stats()
                .await
                .ok()
                .and_then(|s| s.last_synced_at)
                .and_then(|ts| engine::pure::daily_export::parse_rfc3339_to_timestamp(&ts)),
        };

        // 1. Task 1: TMDB Cumulative Export Snapshot Seeder
        let seeder_outcome = match self.seeder.sync_catalog(&*self.catalog_store, force).await {
            Ok(outcome) => {
                tracing::info!("Daily sync: TMDB seeder completed: {outcome:?}");
                outcome
            }
            Err(e) => {
                tracing::warn!("Daily sync: TMDB seeder warning/error: {e}");
                if force {
                    return Err(e);
                }
                SyncOutcome::PartialFailure(format!("Seeder error: {e}"))
            }
        };

        // 2 & 3: Run Task 2 (TMDB Delta Sweeper) and Task 3 (Trending Refresh) concurrently
        let delta_task = async {
            if !force && last_delta_sweep_secs.is_some_and(|last| last / 86400 >= now_secs / 86400)
            {
                tracing::info!(
                    "TMDB delta sweeper skipped: already swept completed UTC days for today"
                );
                return false;
            }

            match crate::worker::delta::sweep_delta_changes_with_window(
                &*self.detail_store,
                &*self.changes_provider,
                self.queue_store.as_deref(),
                self.watchlist_store.as_deref(),
                previous_sync_secs,
                now_secs,
            )
            .await
            {
                Ok(changed_ids) => {
                    tracing::info!(
                        "Daily sync: Delta sweeper completed: {} show(s) marked for re-hydration",
                        changed_ids.len()
                    );
                    true
                }
                Err(e) => {
                    tracing::warn!("Daily sync: Delta sweeper error: {e}");
                    false
                }
            }
        };

        let trending_task = async {
            if let Some(pool) = self.sqlite_engine.pool().await {
                if let Some(key) = self.trending_provider.resolve_api_key().await {
                    match self
                        .trending_provider
                        .refresh_trending_cache(&pool, &key)
                        .await
                    {
                        Ok(count) => {
                            tracing::info!(
                                "Daily sync: Trending refresh completed: {count} show(s) cached"
                            );
                        }
                        Err(e) => {
                            tracing::warn!("Daily sync: Trending refresh error: {e}");
                        }
                    }
                }
            }
        };

        let epg_task = async {
            if let (Some(ref cfg), Some(ref client), Some(ref store)) =
                (&self.config_store, &self.epg_client, &self.epg_store)
            {
                let region = cfg.get_region().await.unwrap_or_else(|_| "GB".to_string());
                let override_url = cfg.get_xmltv_epg_url().await.ok().flatten();
                let urls = client.resolve_epg_urls(override_url.as_deref(), &region);
                if !urls.is_empty() {
                    match client.sync_epg_feeds(&urls, &**store, force).await {
                        Ok(count) => {
                            tracing::info!(
                                "Daily sync: UK XMLTV EPG sync completed: {count} programmes cached"
                            );
                        }
                        Err(e) => {
                            tracing::warn!("Daily sync: UK XMLTV EPG sync error: {e}");
                        }
                    }
                }
            }
        };

        let season_wp_task = async {
            if let (Some(ref cfg), Some(ref client), Some(ref cache)) = (
                &self.config_store,
                &self.tmdb_client,
                &self.watch_provider_cache,
            ) {
                let region = cfg.get_region().await.unwrap_or_else(|_| "GB".to_string());
                if region.eq_ignore_ascii_case("GB") || region.eq_ignore_ascii_case("UK") {
                    if let Ok(watchlist) = self.sqlite_engine.get_watchlist().await {
                        let mut checked_shows = 0usize;
                        let mut checked_seasons = 0usize;
                        let mut confirmed = 0usize;
                        for entry in watchlist {
                            let Some(ref avail) = entry.availability else {
                                continue;
                            };
                            let seasons_to_check = avail.seasons_needing_uk_provider_check();
                            if seasons_to_check.is_empty() {
                                continue;
                            }
                            checked_shows += 1;
                            let mut show_confirmed = false;
                            for season_num in seasons_to_check {
                                checked_seasons += 1;
                                match client
                                    .fetch_tv_watch_providers_cached(
                                        &entry.show_id,
                                        Some(season_num),
                                        &region,
                                        &**cache,
                                    )
                                    .await
                                {
                                    Ok(res) if !res.provider_ids.is_empty() => {
                                        show_confirmed = true;
                                    }
                                    Ok(_) => {}
                                    Err(e) => {
                                        tracing::debug!(
                                            "Daily sync: Season watch/providers check failed for {} S{season_num}: {e}",
                                            entry.show_id
                                        );
                                    }
                                }
                            }
                            if show_confirmed {
                                confirmed += 1;
                            }
                        }
                        if checked_shows > 0 {
                            tracing::info!(
                                "Daily sync: Season watch-provider sweep checked {checked_seasons} season(s) across {checked_shows} watchlist show(s) ({confirmed} with UK providers)"
                            );
                        }
                    }
                }
            }
        };

        let schedule_task = async {
            if let (Some(ref cfg), Some(ref provider), Some(ref store), Some(ref sub_store)) = (
                &self.config_store,
                &self.schedule_provider,
                &self.schedule_store,
                &self.subscription_store,
            ) {
                let region = cfg.get_region().await.unwrap_or_else(|_| "GB".to_string());
                match crate::routes::sync_uk_schedule(&**provider, &**store, &**sub_store, &region)
                    .await
                {
                    Ok(count) => {
                        tracing::info!(
                            "Daily sync: TVMaze schedule sync completed: {count} item(s) synced"
                        );
                    }
                    Err(e) => {
                        tracing::warn!("Daily sync: TVMaze schedule sync error: {e}");
                    }
                }
            }
        };

        let streaming_availability_task = async {
            if let (Some(ref cfg), Some(ref client), Some(ref store)) = (
                &self.config_store,
                &self.streaming_availability_client,
                &self.streaming_availability_store,
            ) {
                if let Some(api_key) = cfg
                    .get_streaming_availability_api_key()
                    .await
                    .ok()
                    .flatten()
                {
                    let region = cfg.get_region().await.unwrap_or_else(|_| "GB".to_string());
                    let use_rapidapi = cfg
                        .get_streaming_availability_use_rapidapi()
                        .await
                        .unwrap_or(false);
                    let enabled_ids: Vec<String> = match &self.subscription_store {
                        Some(sub_store) => sub_store
                            .get_all_providers(&region)
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|p| p.is_enabled)
                            .map(|p| p.id)
                            .collect(),
                        None => Vec::new(),
                    };
                    let catalogs = engine::uk_catalogs_for_enabled_providers(&enabled_ids);
                    match client
                        .sync_upcoming_changes(
                            &api_key,
                            use_rapidapi,
                            &region,
                            &catalogs,
                            &**store,
                            force,
                        )
                        .await
                    {
                        Ok(count) => {
                            tracing::info!(
                                "Daily sync: Streaming Availability sync completed: {count} item(s) synced"
                            );
                        }
                        Err(e) => {
                            tracing::warn!("Daily sync: Streaming Availability sync error: {e}");
                        }
                    }
                }
            }
        };

        let (delta_succeeded, (), (), (), (), ()) = tokio::join!(
            delta_task,
            trending_task,
            epg_task,
            streaming_availability_task,
            schedule_task,
            season_wp_task
        );

        // 4. Advance the delta sweep watermark only when Task 2 succeeded
        if delta_succeeded {
            let _ = self.detail_store.set_last_delta_sweep_at(&now_iso).await;
        }

        if let Err(e) = self.sqlite_engine.wal_checkpoint_truncate().await {
            tracing::debug!("Daily sync: WAL truncate checkpoint skipped: {e}");
        }

        // 5. Post-daily-sync Tier 2 Google Drive DB snapshot (when connected & enabled)
        if let Some(ref backup) = self.backup_coordinator {
            backup.trigger_daily_db_snapshot_if_enabled().await;
        }

        Ok(seeder_outcome)
    }

    /// Triggers a manual sync and requests timer reset on the background loop.
    pub async fn trigger_manual_sync_with_force(
        &self,
        force: bool,
    ) -> Result<SyncOutcome, EngineError> {
        if self.is_syncing.load(Ordering::SeqCst) {
            return Err(EngineError::Conflict(
                "Catalog synchronization already in progress".to_string(),
            ));
        }

        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if self
            .trigger_tx
            .send(ManualSyncCommand { force, reply_tx })
            .await
            .is_err()
        {
            // Background runner is not running; execute directly
            return self.run_sync_pipeline(force).await;
        }

        reply_rx.await.map_err(|_| {
            EngineError::DatabaseError("Daily sync cancelled or channel closed".to_string())
        })?
    }
}

#[async_trait]
impl TmdbSeeder for DailySyncService {
    async fn sync_catalog(
        &self,
        _store: &dyn CatalogStore,
        force: bool,
    ) -> Result<SyncOutcome, EngineError> {
        self.trigger_manual_sync_with_force(force).await
    }

    fn is_syncing(&self) -> bool {
        self.is_syncing.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl DailySyncCoordinator for DailySyncService {
    async fn execute_sync(&self, force: bool) -> Result<SyncOutcome, EngineError> {
        self.run_sync_pipeline(force).await
    }

    fn is_syncing(&self) -> bool {
        self.is_syncing.load(Ordering::SeqCst)
    }

    async fn trigger_manual_sync(&self) -> Result<SyncOutcome, EngineError> {
        self.trigger_manual_sync_with_force(true).await
    }
}

/// Runs the recurring daily sync loop, handling periodic execution, manual triggers, and timer resets.
pub async fn run_daily_sync_loop(
    service: Arc<DailySyncService>,
    interval: Duration,
    trigger_rx: tokio::sync::mpsc::Receiver<ManualSyncCommand>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    run_daily_sync_loop_with_initial_delay(
        service,
        Duration::ZERO,
        interval,
        trigger_rx,
        shutdown_rx,
    )
    .await;
}

/// Runs the recurring daily sync loop with an optional `initial_delay` before the startup sync,
/// allowing initial UI requests to complete without boot-time write contention.
pub async fn run_daily_sync_loop_with_initial_delay(
    service: Arc<DailySyncService>,
    initial_delay: Duration,
    interval: Duration,
    mut trigger_rx: tokio::sync::mpsc::Receiver<ManualSyncCommand>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    // 1. Initial sync on startup (optionally deferred)
    if !*shutdown_rx.borrow() {
        if initial_delay.is_zero() {
            let _ = service.execute_sync(false).await;
        } else {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        return;
                    }
                }
                _ = tokio::time::sleep(initial_delay) => {
                    if !*shutdown_rx.borrow() {
                        let _ = service.execute_sync(false).await;
                    }
                }
                Some(cmd) = trigger_rx.recv() => {
                    let outcome = service.execute_sync(cmd.force).await;
                    let _ = cmd.reply_tx.send(outcome);
                }
            }
        }
    }

    let mut ticker = tokio::time::interval(interval);
    ticker.tick().await; // Consume initial immediate tick

    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = ticker.tick() => {
                let _ = service.execute_sync(false).await;
            }
            Some(cmd) = trigger_rx.recv() => {
                let outcome = service.execute_sync(cmd.force).await;
                let _ = cmd.reply_tx.send(outcome);
                ticker.reset(); // Reset the timer so the next tick is 24h from this trigger!
            }
        }
    }
}

/// Spawns the recurring daily sync loop as a background Tokio task.
pub fn spawn_daily_sync_runner(
    service: Arc<DailySyncService>,
    interval: Duration,
    trigger_rx: tokio::sync::mpsc::Receiver<ManualSyncCommand>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run_daily_sync_loop(service, interval, trigger_rx, shutdown_rx).await;
    })
}

/// Spawns the recurring daily sync loop with an `initial_delay` before the first startup sync.
pub fn spawn_daily_sync_runner_with_initial_delay(
    service: Arc<DailySyncService>,
    initial_delay: Duration,
    interval: Duration,
    trigger_rx: tokio::sync::mpsc::Receiver<ManualSyncCommand>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run_daily_sync_loop_with_initial_delay(
            service,
            initial_delay,
            interval,
            trigger_rx,
            shutdown_rx,
        )
        .await;
    })
}
