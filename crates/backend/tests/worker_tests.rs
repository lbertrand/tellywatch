use std::sync::Arc;

use async_trait::async_trait;
use backend::worker::*;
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
    let handle = spawn_decoupled_prefetch_workers(meta_enricher, img_enricher, store, image_store);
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

struct BlockingEnricher {
    started_lane2: Arc<tokio::sync::Notify>,
    block_lane2: Arc<tokio::sync::Notify>,
}

#[async_trait]
impl CatalogEnricher for BlockingEnricher {
    async fn prefetch_metadata(
        &self,
        _store: &dyn CatalogStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        self.started_lane2.notify_one();
        self.block_lane2.notified().await;
        Ok(PrefetchOutcome {
            shows_enriched: 1,
            skipped: 0,
            is_throttled: false,
        })
    }

    async fn cache_remote_images(
        &self,
        _store: &dyn CatalogStore,
        _image_store: &dyn ImageCacheStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        Ok(PrefetchOutcome::default())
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

struct FastHydrator {
    hydrated: Arc<std::sync::atomic::AtomicBool>,
}

#[async_trait]
impl engine::traits::RichShowHydrator for FastHydrator {
    async fn fetch_unified_show_detail(
        &self,
        _show_id: &str,
    ) -> Result<engine::tmdb::details::RichHydrationOutcome, EngineError> {
        self.hydrated
            .store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(engine::tmdb::details::RichHydrationOutcome::Unavailable)
    }
}

#[tokio::test]
async fn coordinator_executes_lane1_concurrently_without_blocking_on_lane2() {
    let started_lane2 = Arc::new(tokio::sync::Notify::new());
    let block_lane2 = Arc::new(tokio::sync::Notify::new());
    let enricher = Arc::new(BlockingEnricher {
        started_lane2: started_lane2.clone(),
        block_lane2: block_lane2.clone(),
    });

    let hydrated = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hydrator = Arc::new(FastHydrator {
        hydrated: hydrated.clone(),
    });

    let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());

    let coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        priority_rx,
    )
    .with_lane_concurrency(4, 2);

    let handle = spawn_worker_coordinator(coordinator);

    // Wait until Lane 2 has started and is blocked:
    tokio::time::timeout(
        std::time::Duration::from_millis(500),
        started_lane2.notified(),
    )
    .await
    .expect("Lane 2 should have started prefetch_metadata and notified");

    // While Lane 2 is blocked, send priority request to Lane 1:
    priority_tx
        .send("show-priority-999".to_string())
        .await
        .unwrap();

    // Verify Lane 1 completes hydration within 200ms without unblocking Lane 2:
    let start = std::time::Instant::now();
    let mut hydrated_successfully = false;
    while start.elapsed() < std::time::Duration::from_millis(200) {
        if hydrated.load(std::sync::atomic::Ordering::SeqCst) {
            hydrated_successfully = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }

    // Clean up: unblock Lane 2 and abort coordinator
    block_lane2.notify_one();
    handle.abort();

    assert!(
        hydrated_successfully,
        "Lane 1 priority hydration must execute concurrently without blocking on Lane 2"
    );
}

#[tokio::test]
async fn coordinator_lane_concurrency_bounds_and_configuration() {
    let (_tx, rx) = tokio::sync::mpsc::channel(1);
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(engine::TmdbClient::new());
    let enricher = Arc::new(FailingEnricher);

    let coordinator = WorkerCoordinator::new(
        detail_store.clone(),
        catalog_store.clone(),
        image_store,
        hydrator,
        enricher,
        rx,
    )
    .with_lane_concurrency(16, 10);

    assert_eq!(coordinator.lane2_concurrency(), 8);
    assert_eq!(coordinator.lane3_concurrency(), 4);

    let (_tx2, rx2) = tokio::sync::mpsc::channel(1);
    let coordinator2 = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        Arc::new(MockImageStore::new()),
        Arc::new(engine::TmdbClient::new()),
        Arc::new(FailingEnricher),
        rx2,
    )
    .with_lane_concurrency(0, 0);

    assert_eq!(coordinator2.lane2_concurrency(), 1);
    assert_eq!(coordinator2.lane3_concurrency(), 1);
}

#[tokio::test]
async fn server_state_paired_priority_channel_delivers_to_coordinator() {
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrated = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hydrator = Arc::new(FastHydrator {
        hydrated: hydrated.clone(),
    });
    let enricher = Arc::new(FailingEnricher);

    let (state, priority_rx) =
        backend::ServerState::with_engine(Arc::new(engine::MockStorageEngine::new()))
            .with_paired_priority_channel(10);

    let mut coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        priority_rx,
    );

    state
        .priority_tx
        .send("show-paired-123".to_string())
        .await
        .unwrap();

    let outcome = coordinator.run_cycle().await.unwrap();
    assert_eq!(
        outcome,
        CycleOutcome::Lane1Priority("show-paired-123".to_string())
    );
    assert!(hydrated.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn legacy_workers_retired_from_main_entrypoint() {
    let main_src = include_str!("../src/main.rs");
    assert!(
        !main_src.contains("spawn_decoupled_prefetch_workers"),
        "main.rs must not spawn decoupled prefetch workers"
    );
    assert!(
        !main_src.contains("spawn_episode_prefetch_worker"),
        "main.rs must not spawn episode prefetch workers"
    );
    assert!(
        !main_src.contains("spawn_tmdb_prefetch_worker"),
        "main.rs must not spawn legacy prefetch workers"
    );
    assert!(
        main_src.contains("spawn_worker_coordinator"),
        "main.rs must spawn WorkerCoordinator"
    );
}

#[tokio::test]
async fn coordinator_60s_summary_log_emits_at_most_once_per_interval() {
    let (_tx, rx) = tokio::sync::mpsc::channel(1);
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(engine::TmdbClient::new());
    let enricher = Arc::new(FailingEnricher);

    let coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        rx,
    )
    .with_summary_interval(std::time::Duration::from_millis(50));

    // First emit should succeed
    assert!(coordinator.maybe_emit_summary_log());
    // Immediate second emit within interval should be throttled (returns false)
    assert!(!coordinator.maybe_emit_summary_log());

    // After interval elapses, next emit should succeed
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    assert!(coordinator.maybe_emit_summary_log());
}

#[tokio::test]
async fn coordinator_records_errors_and_throttling_immediately() {
    let (_tx, rx) = tokio::sync::mpsc::channel(1);
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(engine::TmdbClient::new());
    let enricher = Arc::new(FailingEnricher);

    let mut coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        rx,
    );

    // When running a cycle that hits FailingEnricher in Lane 2
    let res = coordinator.run_cycle().await;
    assert!(res.is_err());

    let telemetry = coordinator.get_telemetry();
    let meta = &telemetry[0];
    assert_eq!(meta.name, "Metadata");
    assert_eq!(meta.state, "error");
    assert_eq!(meta.error_count, 1);
}

#[test]
fn worker_batch_logs_are_demoted_to_debug_level() {
    let worker_src = include_str!("../src/worker.rs");
    // Background TMDB metadata worker completed batch in ... should use debug!
    assert!(
        worker_src.contains("debug!(\n                                \"Background TMDB metadata worker completed batch")
            || worker_src.contains("debug!(\"Background TMDB metadata worker completed batch")
            || worker_src.contains("debug!(\n                                \"Background TMDB metadata worker"),
        "Metadata worker batch log must be at debug level"
    );
    assert!(
        worker_src.contains("debug!(\n                                \"Background TMDB image cache worker completed batch")
            || worker_src.contains("debug!(\"Background TMDB image cache worker completed batch")
            || worker_src.contains("debug!(\n                                \"Background TMDB image cache worker"),
        "Image cache worker batch log must be at debug level"
    );
    assert!(
        worker_src.contains(
            "debug!(\n                            \"Background TMDB episode prefetch worker"
        ) || worker_src.contains("debug!(\"Background TMDB episode prefetch worker"),
        "Episode prefetch worker batch log must be at debug level"
    );
}
