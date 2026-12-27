use std::sync::Arc;
use std::time::Instant;

use engine::{
    CatalogEnricher, CatalogStore, ConfigStore, DashboardStore, EpgStore, IgnoredShowStore,
    MetadataProvider, QueueStore, ScheduleProvider, ScheduleStore, ShowDetailStore, StorageEngine,
    StreamingAvailabilityClient, StreamingAvailabilityStore, SubscriptionStore, TmdbClient,
    TmdbSeeder, TmdbValidator, WatchProviderCacheStore, WatchlistStore, XmltvEpgClient,
};

/// Application state shared across Axum routes.
#[derive(Clone)]
pub struct ServerState {
    pub engine: Arc<dyn StorageEngine>,
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub schedule_store: Arc<dyn ScheduleStore>,
    pub catalog_store: Arc<dyn CatalogStore>,
    pub watchlist_store: Arc<dyn WatchlistStore>,
    pub ignored_show_store: Arc<dyn IgnoredShowStore>,
    pub show_detail_store: Arc<dyn ShowDetailStore>,
    pub dashboard_store: Arc<dyn DashboardStore>,
    pub config_store: Arc<dyn ConfigStore>,
    pub tmdb_validator: Arc<dyn TmdbValidator>,
    pub schedule_provider: Arc<dyn ScheduleProvider>,
    pub tmdb_provider: Arc<dyn MetadataProvider>,
    pub tmdb_seeder: Arc<dyn TmdbSeeder>,
    pub catalog_enricher: Arc<dyn CatalogEnricher>,
    pub queue_store: Arc<dyn QueueStore>,
    pub priority_tx: tokio::sync::mpsc::Sender<String>,
    pub coordinator: Option<Arc<crate::worker::WorkerCoordinator>>,
    pub backup_coordinator: Option<Arc<crate::worker::CloudBackupCoordinator>>,
    pub epg_store: Option<Arc<dyn EpgStore>>,
    pub epg_client: Option<Arc<XmltvEpgClient>>,
    pub streaming_availability_store: Option<Arc<dyn StreamingAvailabilityStore>>,
    pub streaming_availability_client: Option<Arc<StreamingAvailabilityClient>>,
    pub watch_provider_cache: Option<Arc<dyn WatchProviderCacheStore>>,
    pub tmdb_client: Option<Arc<TmdbClient>>,
    pub bound_port: u16,
    pub stats_cache: Arc<tokio::sync::RwLock<Option<(Instant, shared::models::CatalogStats)>>>,
    pub start_time: Instant,
}

impl ServerState {
    pub fn new(
        engine: Arc<dyn StorageEngine>,
        subscription_store: Arc<dyn SubscriptionStore>,
        schedule_store: Arc<dyn ScheduleStore>,
        config_store: Arc<dyn ConfigStore>,
        tmdb_validator: Arc<dyn TmdbValidator>,
        schedule_provider: Arc<dyn ScheduleProvider>,
        tmdb_provider: Arc<dyn MetadataProvider>,
    ) -> Self {
        Self {
            engine,
            subscription_store,
            schedule_store,
            catalog_store: Arc::new(engine::MockCatalogStore::new()),
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            ignored_show_store: Arc::new(engine::MockIgnoredShowStore::new()),
            show_detail_store: Arc::new(engine::MockShowDetailStore::new()),
            dashboard_store: Arc::new(engine::MockDashboardStore::new()),
            config_store,
            tmdb_validator,
            schedule_provider,
            tmdb_provider,
            tmdb_seeder: Arc::new(engine::MockTmdbSeeder::new()),
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            queue_store: Arc::new(engine::MockQueueStore::new()),
            priority_tx: tokio::sync::mpsc::channel(1024).0,
            coordinator: None,
            backup_coordinator: None,
            epg_store: None,
            epg_client: None,
            streaming_availability_store: None,
            streaming_availability_client: None,
            watch_provider_cache: None,
            tmdb_client: None,
            bound_port: 9090,
            stats_cache: Arc::new(tokio::sync::RwLock::new(None)),
            start_time: Instant::now(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_catalog(
        engine: Arc<dyn StorageEngine>,
        subscription_store: Arc<dyn SubscriptionStore>,
        schedule_store: Arc<dyn ScheduleStore>,
        catalog_store: Arc<dyn CatalogStore>,
        config_store: Arc<dyn ConfigStore>,
        tmdb_validator: Arc<dyn TmdbValidator>,
        schedule_provider: Arc<dyn ScheduleProvider>,
        tmdb_provider: Arc<dyn MetadataProvider>,
        tmdb_seeder: Arc<dyn TmdbSeeder>,
    ) -> Self {
        Self {
            engine,
            subscription_store,
            schedule_store,
            catalog_store,
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            ignored_show_store: Arc::new(engine::MockIgnoredShowStore::new()),
            show_detail_store: Arc::new(engine::MockShowDetailStore::new()),
            dashboard_store: Arc::new(engine::MockDashboardStore::new()),
            config_store,
            tmdb_validator,
            schedule_provider,
            tmdb_provider,
            tmdb_seeder,
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            queue_store: Arc::new(engine::MockQueueStore::new()),
            priority_tx: tokio::sync::mpsc::channel(1024).0,
            coordinator: None,
            backup_coordinator: None,
            epg_store: None,
            epg_client: None,
            streaming_availability_store: None,
            streaming_availability_client: None,
            watch_provider_cache: None,
            tmdb_client: None,
            bound_port: 9090,
            stats_cache: Arc::new(tokio::sync::RwLock::new(None)),
            start_time: Instant::now(),
        }
    }

    pub fn with_engine(engine: Arc<dyn StorageEngine>) -> Self {
        Self {
            engine,
            subscription_store: Arc::new(engine::MockSubscriptionStore::new()),
            schedule_store: Arc::new(engine::MockScheduleStore::new()),
            catalog_store: Arc::new(engine::MockCatalogStore::new()),
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            ignored_show_store: Arc::new(engine::MockIgnoredShowStore::new()),
            show_detail_store: Arc::new(engine::MockShowDetailStore::new()),
            dashboard_store: Arc::new(engine::MockDashboardStore::new()),
            config_store: Arc::new(engine::MockConfigStore::new()),
            tmdb_validator: Arc::new(engine::MockTmdbValidator::new(true)),
            schedule_provider: Arc::new(engine::MockScheduleProvider::new()),
            tmdb_provider: Arc::new(engine::shell::MockMetadataProvider::new()),
            tmdb_seeder: Arc::new(engine::MockTmdbSeeder::new()),
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            queue_store: Arc::new(engine::MockQueueStore::new()),
            priority_tx: tokio::sync::mpsc::channel(1024).0,
            coordinator: None,
            backup_coordinator: None,
            epg_store: None,
            epg_client: None,
            streaming_availability_store: None,
            streaming_availability_client: None,
            watch_provider_cache: None,
            tmdb_client: None,
            bound_port: 9090,
            stats_cache: Arc::new(tokio::sync::RwLock::new(None)),
            start_time: Instant::now(),
        }
    }

    pub fn with_engine_and_subscriptions(
        engine: Arc<dyn StorageEngine>,
        subscription_store: Arc<dyn SubscriptionStore>,
    ) -> Self {
        Self {
            engine,
            subscription_store,
            schedule_store: Arc::new(engine::MockScheduleStore::new()),
            catalog_store: Arc::new(engine::MockCatalogStore::new()),
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            ignored_show_store: Arc::new(engine::MockIgnoredShowStore::new()),
            show_detail_store: Arc::new(engine::MockShowDetailStore::new()),
            dashboard_store: Arc::new(engine::MockDashboardStore::new()),
            config_store: Arc::new(engine::MockConfigStore::new()),
            tmdb_validator: Arc::new(engine::MockTmdbValidator::new(true)),
            schedule_provider: Arc::new(engine::MockScheduleProvider::new()),
            tmdb_provider: Arc::new(engine::shell::MockMetadataProvider::new()),
            tmdb_seeder: Arc::new(engine::MockTmdbSeeder::new()),
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            queue_store: Arc::new(engine::MockQueueStore::new()),
            priority_tx: tokio::sync::mpsc::channel(1024).0,
            coordinator: None,
            backup_coordinator: None,
            epg_store: None,
            epg_client: None,
            streaming_availability_store: None,
            streaming_availability_client: None,
            watch_provider_cache: None,
            tmdb_client: None,
            bound_port: 9090,
            stats_cache: Arc::new(tokio::sync::RwLock::new(None)),
            start_time: Instant::now(),
        }
    }

    pub fn with_catalog_store(mut self, catalog_store: Arc<dyn CatalogStore>) -> Self {
        self.catalog_store = catalog_store;
        self
    }

    pub fn with_watchlist_store(mut self, watchlist_store: Arc<dyn WatchlistStore>) -> Self {
        self.watchlist_store = watchlist_store;
        self
    }

    pub fn with_ignored_show_store(
        mut self,
        ignored_show_store: Arc<dyn IgnoredShowStore>,
    ) -> Self {
        self.ignored_show_store = ignored_show_store;
        self
    }

    pub fn with_show_detail_store(mut self, show_detail_store: Arc<dyn ShowDetailStore>) -> Self {
        self.show_detail_store = show_detail_store;
        self
    }

    pub fn with_dashboard_store(mut self, dashboard_store: Arc<dyn DashboardStore>) -> Self {
        self.dashboard_store = dashboard_store;
        self
    }

    pub fn with_queue_store(mut self, queue_store: Arc<dyn QueueStore>) -> Self {
        self.queue_store = queue_store;
        self
    }

    pub fn with_priority_tx(mut self, priority_tx: tokio::sync::mpsc::Sender<String>) -> Self {
        self.priority_tx = priority_tx;
        self
    }

    pub fn with_paired_priority_channel(
        mut self,
        buffer: usize,
    ) -> (Self, tokio::sync::mpsc::Receiver<String>) {
        let (tx, rx) = tokio::sync::mpsc::channel(buffer);
        self.priority_tx = tx;
        (self, rx)
    }

    pub fn with_tmdb_seeder(mut self, tmdb_seeder: Arc<dyn TmdbSeeder>) -> Self {
        self.tmdb_seeder = tmdb_seeder;
        self
    }

    pub fn with_catalog_enricher(mut self, catalog_enricher: Arc<dyn CatalogEnricher>) -> Self {
        self.catalog_enricher = catalog_enricher;
        self
    }

    pub fn with_coordinator(mut self, coordinator: Arc<crate::worker::WorkerCoordinator>) -> Self {
        self.coordinator = Some(coordinator);
        self
    }

    pub fn with_backup_coordinator(
        mut self,
        backup_coordinator: Arc<crate::worker::CloudBackupCoordinator>,
    ) -> Self {
        self.backup_coordinator = Some(backup_coordinator);
        self
    }

    pub fn with_bound_port(mut self, port: u16) -> Self {
        self.bound_port = port;
        self
    }

    pub fn with_epg_store(mut self, epg_store: Arc<dyn EpgStore>) -> Self {
        self.epg_store = Some(epg_store);
        self
    }

    pub fn with_epg_client(mut self, epg_client: Arc<XmltvEpgClient>) -> Self {
        self.epg_client = Some(epg_client);
        self
    }

    pub fn with_streaming_availability_store(
        mut self,
        streaming_availability_store: Arc<dyn StreamingAvailabilityStore>,
    ) -> Self {
        self.streaming_availability_store = Some(streaming_availability_store);
        self
    }

    pub fn with_streaming_availability_client(
        mut self,
        streaming_availability_client: Arc<StreamingAvailabilityClient>,
    ) -> Self {
        self.streaming_availability_client = Some(streaming_availability_client);
        self
    }

    pub fn with_watch_provider_cache(mut self, cache: Arc<dyn WatchProviderCacheStore>) -> Self {
        self.watch_provider_cache = Some(cache);
        self
    }

    pub fn with_tmdb_client(mut self, tmdb_client: Arc<TmdbClient>) -> Self {
        self.tmdb_client = Some(tmdb_client);
        self
    }

    pub fn uptime_seconds(&self) -> u64 {
        self.start_time.elapsed().as_secs()
    }

    /// Retrieves catalog statistics using a 5-second in-memory cache to prevent repeated database scans.
    pub async fn get_cached_catalog_stats(
        &self,
    ) -> Result<shared::models::CatalogStats, shared::models::EngineError> {
        fetch_cached_catalog_stats(&*self.tmdb_seeder, &*self.catalog_store, &self.stats_cache)
            .await
    }
}

/// Extractor state for configuration endpoints.
#[derive(Clone)]
pub struct ConfigState {
    pub config_store: Arc<dyn ConfigStore>,
    pub tmdb_validator: Arc<dyn TmdbValidator>,
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub tmdb_provider: Arc<dyn MetadataProvider>,
    pub epg_store: Option<Arc<dyn EpgStore>>,
    pub streaming_availability_store: Option<Arc<dyn StreamingAvailabilityStore>>,
}

impl axum::extract::FromRef<ServerState> for ConfigState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            config_store: state.config_store.clone(),
            tmdb_validator: state.tmdb_validator.clone(),
            subscription_store: state.subscription_store.clone(),
            tmdb_provider: state.tmdb_provider.clone(),
            epg_store: state.epg_store.clone(),
            streaming_availability_store: state.streaming_availability_store.clone(),
        }
    }
}

/// Extractor state for subscription endpoints.
#[derive(Clone)]
pub struct SubscriptionState {
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub config_store: Arc<dyn ConfigStore>,
    pub backup_coordinator: Option<Arc<crate::worker::CloudBackupCoordinator>>,
}

impl axum::extract::FromRef<ServerState> for SubscriptionState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            subscription_store: state.subscription_store.clone(),
            config_store: state.config_store.clone(),
            backup_coordinator: state.backup_coordinator.clone(),
        }
    }
}

/// Extractor state for schedule endpoints.
#[derive(Clone)]
pub struct ScheduleState {
    pub schedule_store: Arc<dyn ScheduleStore>,
    pub schedule_provider: Arc<dyn ScheduleProvider>,
    pub tmdb_provider: Arc<dyn MetadataProvider>,
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub config_store: Arc<dyn ConfigStore>,
    pub epg_store: Option<Arc<dyn EpgStore>>,
    pub epg_client: Option<Arc<XmltvEpgClient>>,
    pub streaming_availability_store: Option<Arc<dyn StreamingAvailabilityStore>>,
    pub streaming_availability_client: Option<Arc<StreamingAvailabilityClient>>,
}

impl axum::extract::FromRef<ServerState> for ScheduleState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            schedule_store: state.schedule_store.clone(),
            schedule_provider: state.schedule_provider.clone(),
            tmdb_provider: state.tmdb_provider.clone(),
            subscription_store: state.subscription_store.clone(),
            config_store: state.config_store.clone(),
            epg_store: state.epg_store.clone(),
            epg_client: state.epg_client.clone(),
            streaming_availability_store: state.streaming_availability_store.clone(),
            streaming_availability_client: state.streaming_availability_client.clone(),
        }
    }
}

/// Extractor state for catalog and search endpoints.
#[derive(Clone)]
pub struct CatalogState {
    pub catalog_store: Arc<dyn CatalogStore>,
    pub tmdb_seeder: Arc<dyn TmdbSeeder>,
    pub catalog_enricher: Arc<dyn CatalogEnricher>,
    pub coordinator: Option<Arc<crate::worker::WorkerCoordinator>>,
    pub stats_cache: Arc<tokio::sync::RwLock<Option<(Instant, shared::models::CatalogStats)>>>,
}

impl CatalogState {
    /// Retrieves catalog statistics using a 5-second in-memory cache to prevent repeated database scans.
    pub async fn get_cached_catalog_stats(
        &self,
    ) -> Result<shared::models::CatalogStats, shared::models::EngineError> {
        fetch_cached_catalog_stats(&*self.tmdb_seeder, &*self.catalog_store, &self.stats_cache)
            .await
    }
}

impl axum::extract::FromRef<ServerState> for CatalogState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            catalog_store: state.catalog_store.clone(),
            tmdb_seeder: state.tmdb_seeder.clone(),
            catalog_enricher: state.catalog_enricher.clone(),
            coordinator: state.coordinator.clone(),
            stats_cache: state.stats_cache.clone(),
        }
    }
}

/// Extractor state for watchlist and progress tracking endpoints.
#[derive(Clone)]
pub struct WatchlistState {
    pub watchlist_store: Arc<dyn WatchlistStore>,
    pub backup_coordinator: Option<Arc<crate::worker::CloudBackupCoordinator>>,
}

impl axum::extract::FromRef<ServerState> for WatchlistState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            watchlist_store: state.watchlist_store.clone(),
            backup_coordinator: state.backup_coordinator.clone(),
        }
    }
}

/// Extractor state for ignored-show endpoints.
#[derive(Clone)]
pub struct IgnoredShowState {
    pub ignored_show_store: Arc<dyn IgnoredShowStore>,
    pub backup_coordinator: Option<Arc<crate::worker::CloudBackupCoordinator>>,
}

impl axum::extract::FromRef<ServerState> for IgnoredShowState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            ignored_show_store: state.ignored_show_store.clone(),
            backup_coordinator: state.backup_coordinator.clone(),
        }
    }
}

/// Extractor state for cloud backup and restore endpoints.
#[derive(Clone)]
pub struct BackupState {
    pub backup_coordinator: Option<Arc<crate::worker::CloudBackupCoordinator>>,
    pub config_store: Arc<dyn ConfigStore>,
    pub bound_port: u16,
}

impl axum::extract::FromRef<ServerState> for BackupState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            backup_coordinator: state.backup_coordinator.clone(),
            config_store: state.config_store.clone(),
            bound_port: state.bound_port,
        }
    }
}

/// Extractor state for show detail and priority hydration endpoints.
#[derive(Clone)]
pub struct ShowsState {
    pub show_detail_store: Arc<dyn ShowDetailStore>,
    pub catalog_store: Arc<dyn CatalogStore>,
    pub queue_store: Arc<dyn QueueStore>,
    pub priority_tx: tokio::sync::mpsc::Sender<String>,
    pub config_store: Arc<dyn ConfigStore>,
    pub watch_provider_cache: Option<Arc<dyn WatchProviderCacheStore>>,
    pub tmdb_client: Option<Arc<TmdbClient>>,
}

impl axum::extract::FromRef<ServerState> for ShowsState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            show_detail_store: state.show_detail_store.clone(),
            catalog_store: state.catalog_store.clone(),
            queue_store: state.queue_store.clone(),
            priority_tx: state.priority_tx.clone(),
            config_store: state.config_store.clone(),
            watch_provider_cache: state.watch_provider_cache.clone(),
            tmdb_client: state.tmdb_client.clone(),
        }
    }
}

/// Extractor state for dashboard endpoint.
#[derive(Clone)]
pub struct DashboardState {
    pub dashboard_store: Arc<dyn DashboardStore>,
}

impl axum::extract::FromRef<ServerState> for DashboardState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            dashboard_store: state.dashboard_store.clone(),
        }
    }
}

async fn fetch_cached_catalog_stats(
    tmdb_seeder: &dyn TmdbSeeder,
    catalog_store: &dyn CatalogStore,
    stats_cache: &tokio::sync::RwLock<Option<(Instant, shared::models::CatalogStats)>>,
) -> Result<shared::models::CatalogStats, shared::models::EngineError> {
    if tmdb_seeder.is_syncing() {
        let mut guard = stats_cache.write().await;
        *guard = None;
        return catalog_store.get_catalog_stats().await;
    }

    {
        let guard = stats_cache.read().await;
        if let Some((cached_at, stats)) = guard.as_ref() {
            let ttl = if stats.pending_updates > 0 {
                std::time::Duration::from_secs(1)
            } else {
                std::time::Duration::from_secs(5)
            };
            if cached_at.elapsed() < ttl {
                return Ok(stats.clone());
            }
        }
    }
    let stats = catalog_store.get_catalog_stats().await?;
    {
        let mut guard = stats_cache.write().await;
        *guard = Some((Instant::now(), stats.clone()));
    }
    Ok(stats)
}
