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

#[allow(dead_code)]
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

struct BlockingLane2Hydrator {
    started_lane2: Arc<tokio::sync::Notify>,
    block_lane2: Arc<tokio::sync::Notify>,
    hydrated: Arc<std::sync::atomic::AtomicBool>,
}

#[async_trait]
impl engine::traits::RichShowHydrator for BlockingLane2Hydrator {
    async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<engine::tmdb::details::RichHydrationOutcome, EngineError> {
        if show_id == "show-priority-999" {
            self.hydrated
                .store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(engine::tmdb::details::RichHydrationOutcome::Unavailable)
        } else {
            self.started_lane2.notify_one();
            self.block_lane2.notified().await;
            Ok(engine::tmdb::details::RichHydrationOutcome::Unavailable)
        }
    }
}

#[tokio::test]
async fn coordinator_executes_lane1_concurrently_without_blocking_on_lane2() {
    let started_lane2 = Arc::new(tokio::sync::Notify::new());
    let block_lane2 = Arc::new(tokio::sync::Notify::new());
    let enricher = Arc::new(FailingEnricher);

    let hydrated = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hydrator = Arc::new(BlockingLane2Hydrator {
        started_lane2: started_lane2.clone(),
        block_lane2: block_lane2.clone(),
        hydrated: hydrated.clone(),
    });

    let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "show-catalog-1".to_string(),
            title: "Catalog Show 1".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();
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
    .expect("Lane 2 should have started hydration and notified");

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

struct FailingHydrator;

#[async_trait]
impl engine::traits::RichShowHydrator for FailingHydrator {
    async fn fetch_unified_show_detail(
        &self,
        _show_id: &str,
    ) -> Result<engine::tmdb::details::RichHydrationOutcome, EngineError> {
        Err(EngineError::DatabaseError("prefetch failure".to_string()))
    }
}

#[tokio::test]
async fn coordinator_records_errors_and_throttling_immediately() {
    let (_tx, rx) = tokio::sync::mpsc::channel(1);
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "show-fail-lane2".to_string(),
            title: "Failing Show".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(FailingHydrator);
    let enricher = Arc::new(FailingEnricher);

    let mut coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        rx,
    );

    // When running a cycle that hits FailingHydrator in Lane 2
    let res = coordinator.run_cycle().await;
    assert!(res.is_err());

    let telemetry = coordinator.get_telemetry();
    let cat = &telemetry[0];
    assert_eq!(cat.name, "Catalog Data");
    assert_eq!(cat.state, "error");
    assert_eq!(cat.error_count, 1);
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

mod bdd_dynamic_tmdb_api_key_and_lane2_unified_hydration {
    use super::*;
    use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
    use engine::StorageEngine;
    use shared::models::{EpisodeRecord, RichShowDetail, SeasonSummary};
    use std::time::Duration;

    #[tokio::test]
    async fn given_valid_tmdb_key_in_config_store_when_client_calls_tmdb_then_request_authenticates(
    ) {
        use axum::http::StatusCode;
        use axum::response::IntoResponse;
        use axum::routing::get;
        use axum::Router;
        use tokio::net::TcpListener;

        let app = Router::new().route(
            "/3/tv/123",
            get(|headers: axum::http::HeaderMap| async move {
                let auth = headers.get("authorization").and_then(|v| v.to_str().ok());
                if auth == Some("Bearer eyJhbGciOiJIUzI1NiJ9.test_token") {
                    (
                        StatusCode::OK,
                        r#"{"id":123,"name":"Test TV","overview":"Overview"}"#,
                    )
                        .into_response()
                } else {
                    (
                        StatusCode::UNAUTHORIZED,
                        r#"{"status_code":7,"status_message":"Unauthorized"}"#,
                    )
                        .into_response()
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let config_store = Arc::new(engine::config::MockConfigStore::with_key(
            "eyJhbGciOiJIUzI1NiJ9.test_token",
        ));
        let client = engine::TmdbClient::new()
            .with_base_url(format!("http://{addr}"))
            .with_config_store(config_store);

        let outcome = client.fetch_unified_show_detail("123").await;
        assert!(
            outcome.is_ok(),
            "Request must authenticate using key from ConfigStore, got: {:?}",
            outcome.err()
        );
    }

    #[tokio::test]
    async fn given_unhydrated_shows_in_sqlite_when_lane2_sweeps_then_hydrates_metadata_and_episodes_in_one_call(
    ) {
        use engine::StorageEngine;

        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("lane2_test.db");
        let sqlite_engine = Arc::new(engine::SqliteEngine::new(db_path));
        sqlite_engine.initialize().await.unwrap();

        sqlite_engine
            .upsert_shows(&[shared::models::ShowSearchResult {
                id: "999".to_string(),
                title: "Unhydrated Show".to_string(),
                overview: None,
                poster_url: None,
                popularity: Some(100.0),
                ..Default::default()
            }])
            .await
            .unwrap();

        let pool = sqlite_engine.pool().await.unwrap();
        let row: (i64, i64) =
            sqlx::query_as("SELECT metadata_status, episodes_status FROM shows WHERE id = '999'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(row.0, 0, "Initial metadata_status must be 0 (Pending)");
        assert_eq!(row.1, 0, "Initial episodes_status must be 0 (Pending)");

        struct UnifiedMockHydrator;
        #[async_trait]
        impl engine::traits::RichShowHydrator for UnifiedMockHydrator {
            async fn fetch_unified_show_detail(
                &self,
                show_id: &str,
            ) -> Result<RichHydrationOutcome, EngineError> {
                let detail = RichShowDetail {
                    id: show_id.to_string(),
                    title: "Hydrated Title".to_string(),
                    overview: Some("Rich Overview".to_string()),
                    poster_url: Some("https://image.tmdb.org/t/p/w500/poster.jpg".to_string()),
                    release_year: Some(2024),
                    ..Default::default()
                };
                let seasons = vec![SeasonSummary {
                    season_number: 1,
                    episode_count: 1,
                    name: "Season 1".to_string(),
                    ..Default::default()
                }];
                let episodes = vec![EpisodeRecord {
                    show_id: show_id.to_string(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Pilot".to_string(),
                    overview: Some("Pilot episode overview".to_string()),
                    ..Default::default()
                }];
                Ok(RichHydrationOutcome::Hydrated(HydratedShowPayload {
                    detail,
                    seasons,
                    episodes,
                }))
            }
        }

        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);
        let coordinator = WorkerCoordinator::new(
            sqlite_engine.clone(),
            sqlite_engine.clone(),
            Arc::new(MockImageStore::new()),
            Arc::new(UnifiedMockHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        )
        .with_lane_concurrency(4, 4);
        let telemetry = coordinator.telemetry();
        let handle = coordinator.clone().spawn();

        let mut attempts = 0;
        while telemetry.catalog.processed_count() < 1 && attempts < 50 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            attempts += 1;
        }
        coordinator.shutdown();
        let _ = handle.await;

        assert_eq!(telemetry.catalog.processed_count(), 1);

        let after_row: (i64, i64, Option<String>) = sqlx::query_as(
            "SELECT metadata_status, episodes_status, overview FROM shows WHERE id = '999'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            engine::traits::ShowSyncStatus::from_db_value(after_row.0),
            engine::traits::ShowSyncStatus::Completed,
            "metadata_status must transition to Completed"
        );
        assert_eq!(
            shared::models::EpisodeSyncStatus::from_db_value(after_row.1),
            shared::models::EpisodeSyncStatus::Completed,
            "episodes_status must transition to Completed"
        );
        assert_eq!(after_row.2, Some("Rich Overview".to_string()));

        let ep_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM episodes WHERE show_id = '999'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            ep_count.0, 1,
            "Episodes table must be populated by unified 1-call hydration"
        );
    }

    #[tokio::test]
    async fn given_show_with_metadata_but_missing_episodes_when_lane2_sweeps_then_hydrates_episodes(
    ) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("lane2_episodes_test.db");
        let sqlite_engine = Arc::new(engine::SqliteEngine::new(db_path));
        sqlite_engine.initialize().await.unwrap();

        // Show already has metadata (status = 1), but missing episodes (status = 0)
        let pool = sqlite_engine.pool().await.unwrap();
        sqlx::query(
            r#"INSERT INTO shows (id, title, popularity, metadata_status, episodes_status, needs_update)
               VALUES ('show_missing_episodes', 'Has Meta No Ep', 90.0, 1, 0, 0)"#,
        )
        .execute(&pool)
        .await
        .unwrap();

        // Verify get_shows_needing_hydration picks it up
        let needing = sqlite_engine.get_shows_needing_hydration(10).await.unwrap();
        assert_eq!(needing.len(), 1);
        assert_eq!(needing[0].id, "show_missing_episodes");

        struct EpMockHydrator;
        #[async_trait]
        impl engine::traits::RichShowHydrator for EpMockHydrator {
            async fn fetch_unified_show_detail(
                &self,
                show_id: &str,
            ) -> Result<RichHydrationOutcome, EngineError> {
                let detail = RichShowDetail {
                    id: show_id.to_string(),
                    title: "Has Meta No Ep".to_string(),
                    ..Default::default()
                };
                let seasons = vec![SeasonSummary {
                    season_number: 1,
                    episode_count: 2,
                    name: "Season 1".to_string(),
                    ..Default::default()
                }];
                let episodes = vec![
                    EpisodeRecord {
                        show_id: show_id.to_string(),
                        season_number: 1,
                        episode_number: 1,
                        name: "Ep 1".to_string(),
                        ..Default::default()
                    },
                    EpisodeRecord {
                        show_id: show_id.to_string(),
                        season_number: 1,
                        episode_number: 2,
                        name: "Ep 2".to_string(),
                        ..Default::default()
                    },
                ];
                Ok(RichHydrationOutcome::Hydrated(HydratedShowPayload {
                    detail,
                    seasons,
                    episodes,
                }))
            }
        }

        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);
        let coordinator = WorkerCoordinator::new(
            sqlite_engine.clone(),
            sqlite_engine.clone(),
            Arc::new(MockImageStore::new()),
            Arc::new(EpMockHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        )
        .with_lane_concurrency(4, 4);

        let telemetry = coordinator.telemetry();
        let handle = coordinator.clone().spawn();

        let mut attempts = 0;
        while telemetry.catalog.processed_count() < 1 && attempts < 50 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            attempts += 1;
        }
        coordinator.shutdown();
        let _ = handle.await;

        assert_eq!(telemetry.catalog.processed_count(), 1);

        let after_row: (i64, i64) = sqlx::query_as(
            "SELECT metadata_status, episodes_status FROM shows WHERE id = 'show_missing_episodes'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(after_row.0, 1, "metadata_status must remain Completed");
        assert_eq!(
            after_row.1, 1,
            "episodes_status must transition to Completed (1)"
        );

        // Now get_shows_needing_hydration should return empty
        let needing_after = sqlite_engine.get_shows_needing_hydration(10).await.unwrap();
        assert!(
            needing_after.is_empty(),
            "Hydrated show must no longer need hydration"
        );
    }

    #[tokio::test]
    async fn given_401_unauthorized_when_lane2_sweeps_then_logs_error_and_backs_off_without_crashing(
    ) {
        struct AuthFailingHydrator;
        #[async_trait]
        impl engine::traits::RichShowHydrator for AuthFailingHydrator {
            async fn fetch_unified_show_detail(
                &self,
                _show_id: &str,
            ) -> Result<RichHydrationOutcome, EngineError> {
                Err(EngineError::ConnectionFailed(
                    "TMDB rich hydration failed (HTTP 401: 401 Unauthorized)".to_string(),
                ))
            }
        }

        let catalog_store = Arc::new(MockCatalogStore::new());
        catalog_store
            .upsert_shows(&[shared::models::ShowSearchResult {
                id: "401-show".to_string(),
                title: "Show 401".to_string(),
                overview: None,
                poster_url: None,
                ..Default::default()
            }])
            .await
            .unwrap();

        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);
        let coordinator = WorkerCoordinator::new(
            detail_store,
            catalog_store,
            Arc::new(MockImageStore::new()),
            Arc::new(AuthFailingHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        );
        let telemetry = coordinator.telemetry();
        let handle = coordinator.clone().spawn();

        let mut attempts = 0;
        while telemetry.catalog.error_count() == 0 && attempts < 50 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            attempts += 1;
        }

        assert!(telemetry.catalog.error_count() >= 1);
        coordinator.shutdown();
        let res = tokio::time::timeout(Duration::from_secs(1), handle).await;
        assert!(
            res.is_ok(),
            "Coordinator must shut down cleanly without crashing"
        );
    }
}

mod bdd_unified_lane2_catalog_data_telemetry {
    use super::*;
    use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
    use engine::StorageEngine;
    use shared::models::{EpisodeRecord, RichShowDetail, SeasonSummary};
    use std::time::Duration;

    struct SuccessMockHydrator;

    #[async_trait]
    impl engine::traits::RichShowHydrator for SuccessMockHydrator {
        async fn fetch_unified_show_detail(
            &self,
            show_id: &str,
        ) -> Result<RichHydrationOutcome, EngineError> {
            Ok(RichHydrationOutcome::Hydrated(HydratedShowPayload {
                detail: RichShowDetail {
                    id: show_id.to_string(),
                    title: "Show Title".to_string(),
                    ..Default::default()
                },
                seasons: vec![SeasonSummary {
                    season_number: 1,
                    episode_count: 1,
                    name: "Season 1".to_string(),
                    ..Default::default()
                }],
                episodes: vec![EpisodeRecord {
                    show_id: show_id.to_string(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Episode 1".to_string(),
                    ..Default::default()
                }],
            }))
        }
    }

    #[tokio::test]
    async fn given_show_hydrated_in_lane2_sweep_when_execute_hydration_completes_then_unified_catalog_data_counter_increments(
    ) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("lane2_unified_test.db");
        let sqlite_engine = Arc::new(engine::SqliteEngine::new(db_path));
        sqlite_engine.initialize().await.unwrap();

        sqlite_engine
            .upsert_shows(&[shared::models::ShowSearchResult {
                id: "show-lane2".to_string(),
                title: "Lane 2 Show".to_string(),
                ..Default::default()
            }])
            .await
            .unwrap();

        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);
        let coordinator = WorkerCoordinator::new(
            sqlite_engine.clone(),
            sqlite_engine.clone(),
            Arc::new(MockImageStore::new()),
            Arc::new(SuccessMockHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        );
        let telemetry = coordinator.telemetry();
        let handle = coordinator.clone().spawn();

        let mut attempts = 0;
        while telemetry.catalog.processed_count() < 1 && attempts < 50 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            attempts += 1;
        }
        coordinator.shutdown();
        let _ = handle.await;

        assert_eq!(telemetry.catalog.processed_count(), 1);
        assert_eq!(telemetry.catalog.name(), "Catalog Data");
    }

    #[tokio::test]
    async fn given_show_hydrated_in_lane1_priority_when_execute_hydration_completes_then_unified_catalog_data_counter_increments(
    ) {
        let catalog_store = Arc::new(MockCatalogStore::new());
        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
        let coordinator = WorkerCoordinator::new(
            detail_store,
            catalog_store,
            Arc::new(MockImageStore::new()),
            Arc::new(SuccessMockHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        );
        let telemetry = coordinator.telemetry();
        let handle = coordinator.clone().spawn();

        priority_tx.send("show-lane1".to_string()).await.unwrap();

        let mut attempts = 0;
        while telemetry.catalog.processed_count() < 1 && attempts < 50 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            attempts += 1;
        }
        coordinator.shutdown();
        let _ = handle.await;

        assert_eq!(telemetry.catalog.processed_count(), 1);
    }

    #[tokio::test]
    async fn given_worker_coordinator_when_querying_telemetry_then_catalog_data_stream_accurately_reflects_active_and_processed(
    ) {
        let catalog_store = Arc::new(MockCatalogStore::new());
        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);
        let coordinator = WorkerCoordinator::new(
            detail_store,
            catalog_store,
            Arc::new(MockImageStore::new()),
            Arc::new(SuccessMockHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        );

        let telemetry_list = coordinator.get_telemetry();
        assert_eq!(
            telemetry_list.len(),
            2,
            "Telemetry should contain exactly 2 streams: Catalog Data and Images"
        );
        assert_eq!(telemetry_list[0].name, "Catalog Data");
        assert_eq!(telemetry_list[1].name, "Images");
    }
}

mod bdd_automated_24h_tmdb_delta_sweeper {
    use super::*;
    use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
    use engine::traits::{RichShowHydrator, TmdbChangesProvider};
    use shared::models::{EpisodeRecord, RichShowDetail, SeasonSummary};
    use std::time::Duration;

    struct DeltaTestHydrator;

    #[async_trait]
    impl RichShowHydrator for DeltaTestHydrator {
        async fn fetch_unified_show_detail(
            &self,
            show_id: &str,
        ) -> Result<RichHydrationOutcome, EngineError> {
            Ok(RichHydrationOutcome::Hydrated(HydratedShowPayload {
                detail: RichShowDetail {
                    id: show_id.to_string(),
                    title: "Swept Show".to_string(),
                    ..Default::default()
                },
                seasons: vec![SeasonSummary {
                    season_number: 1,
                    episode_count: 1,
                    name: "Season 1".to_string(),
                    ..Default::default()
                }],
                episodes: vec![EpisodeRecord {
                    show_id: show_id.to_string(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Pilot".to_string(),
                    air_date: None,
                    overview: None,
                    ..Default::default()
                }],
            }))
        }
    }

    struct MockDeltaChangesProvider {
        changed: Vec<String>,
    }

    #[async_trait]
    impl TmdbChangesProvider for MockDeltaChangesProvider {
        async fn fetch_changed_show_ids(
            &self,
            _start_date: &str,
            _end_date: &str,
        ) -> Result<Vec<String>, EngineError> {
            Ok(self.changed.clone())
        }
    }

    #[tokio::test]
    async fn given_24h_timer_trigger_when_delta_sweeper_runs_then_flags_shows_and_lane1_rehydrates()
    {
        let catalog_store = Arc::new(MockCatalogStore::new());
        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);

        let provider = Arc::new(MockDeltaChangesProvider {
            changed: vec!["tmdb-delta-100".to_string()],
        });

        let coordinator = WorkerCoordinator::new(
            detail_store.clone(),
            catalog_store,
            Arc::new(MockImageStore::new()),
            Arc::new(DeltaTestHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        )
        .with_changes_provider(provider)
        .with_delta_sweep_interval(Duration::from_millis(15));

        let handle = spawn_worker_coordinator(coordinator.clone());

        // Wait for delta sweeper to flag and Lane 1 to re-hydrate
        let mut rehydrated = false;
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            if coordinator.telemetry().catalog.processed_count() >= 1 {
                rehydrated = true;
                break;
            }
        }

        coordinator.shutdown();
        let _ = handle.await;

        assert!(
            rehydrated,
            "Lane 1 must rehydrate show flagged by automated delta sweeper"
        );
    }

    #[tokio::test]
    async fn given_show_in_tmdb_jobs_queue_when_coordinator_cycles_then_hydrates_and_completes_job() {
        use engine::traits::{QueueStore, ShowDetailStore};

        let catalog_store = Arc::new(MockCatalogStore::new());
        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let queue_store = Arc::new(engine::MockQueueStore::new());
        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);

        queue_store
            .push_tmdb_job("show", "tmdb-queued-show-42", 0, 100, 50.0)
            .await
            .expect("push job to queue");

        assert!(
            queue_store
                .is_show_pending_hydration("tmdb-queued-show-42")
                .await
                .expect("check pending hydration"),
            "Show must be pending hydration initially"
        );

        let mut coordinator = WorkerCoordinator::new(
            detail_store.clone(),
            catalog_store,
            Arc::new(MockImageStore::new()),
            Arc::new(DeltaTestHydrator),
            Arc::new(FailingEnricher),
            priority_rx,
        )
        .with_queue_store(queue_store.clone());

        let outcome = coordinator.run_cycle().await.expect("run coordination cycle");
        assert!(
            matches!(outcome, CycleOutcome::Lane1Priority(ref id) if id == "tmdb-queued-show-42"),
            "Expected Lane1Priority for queued job, got {:?}",
            outcome
        );

        // Verify the job was marked completed in the queue
        assert!(
            !queue_store
                .is_show_pending_hydration("tmdb-queued-show-42")
                .await
                .expect("check pending hydration after completion"),
            "Show should no longer be pending hydration once completed"
        );

        // Verify detail store now has the hydrated show
        let detail = detail_store
            .get_show_detail("tmdb-queued-show-42")
            .await
            .expect("fetch show detail");
        assert!(detail.is_some(), "Hydrated show must be saved in detail store");
        assert_eq!(detail.unwrap().title, "Swept Show");

        // Next cycle with an empty queue must yield Idle (legacy table scans disconnected)
        let next_outcome = coordinator.run_cycle().await.expect("run second cycle");
        assert_eq!(
            next_outcome,
            CycleOutcome::Idle,
            "Coordinator must return Idle without executing legacy table scans when queue is empty"
        );
    }

    #[tokio::test]
    async fn given_delta_sweeper_with_queue_store_then_enqueues_tmdb_jobs_at_priority_10() {
        use engine::traits::QueueStore;
        use backend::worker::delta::sweep_delta_changes_with_queue;

        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let queue_store = Arc::new(engine::MockQueueStore::new());
        let provider = Arc::new(MockDeltaChangesProvider {
            changed: vec!["tmdb-delta-show-99".to_string()],
        });

        let changed = sweep_delta_changes_with_queue(
            &*detail_store,
            &*provider,
            Some(&*queue_store),
        )
        .await
        .expect("sweep delta changes");

        assert_eq!(changed, vec!["tmdb-delta-show-99"]);

        // Verify the show was enqueued into tmdb_jobs
        let claimed = queue_store.claim_tmdb_jobs(1, 60).await.expect("claim jobs");
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].show_id, "tmdb-delta-show-99");
        assert_eq!(claimed[0].priority, 10);
    }

    #[tokio::test]
    async fn given_show_hydration_with_queue_store_then_enqueues_season_jobs_and_still_jobs() {
        use backend::worker::lanes::{execute_hydration_with_queue, execute_season_hydration};
        use engine::traits::QueueStore;

        struct MultiSeasonHydrator;
        #[async_trait]
        impl engine::traits::RichShowHydrator for MultiSeasonHydrator {
            async fn fetch_unified_show_detail(
                &self,
                show_id: &str,
            ) -> Result<engine::tmdb::details::RichHydrationOutcome, shared::models::EngineError> {
                let detail = shared::models::RichShowDetail {
                    id: show_id.to_string(),
                    title: "Multi Season Show".to_string(),
                    popularity: Some(85.0),
                    ..Default::default()
                };
                let seasons = vec![
                    shared::models::SeasonSummary {
                        season_number: 1,
                        episode_count: 10,
                        name: "Season 1".to_string(),
                        poster_url: None,
                        overview: None,
                    },
                    shared::models::SeasonSummary {
                        season_number: 2,
                        episode_count: 8,
                        name: "Season 2".to_string(),
                        poster_url: None,
                        overview: None,
                    },
                ];
                let episodes = vec![shared::models::EpisodeRecord {
                    show_id: show_id.to_string(),
                    season_number: 2,
                    episode_number: 1,
                    name: "S2E1".to_string(),
                    air_date: Some("2026-01-01".to_string()),
                    overview: None,
                    still_path: Some("/still_s2_e1.jpg".to_string()),
                    runtime: None,
                }];
                Ok(engine::tmdb::details::RichHydrationOutcome::Hydrated(
                    engine::tmdb::details::HydratedShowPayload {
                        detail,
                        seasons,
                        episodes,
                    },
                ))
            }

            async fn fetch_season_details(
                &self,
                show_id: &str,
                season_number: u32,
            ) -> Result<Option<(shared::models::SeasonSummary, Vec<shared::models::EpisodeRecord>)>, shared::models::EngineError> {
                let season = shared::models::SeasonSummary {
                    season_number,
                    episode_count: 5,
                    name: format!("Season {season_number}"),
                    poster_url: None,
                    overview: None,
                };
                let episodes = vec![shared::models::EpisodeRecord {
                    show_id: show_id.to_string(),
                    season_number,
                    episode_number: 1,
                    name: format!("S{season_number}E1"),
                    air_date: Some("2025-01-01".to_string()),
                    overview: None,
                    still_path: Some(format!("/still_s{season_number}_e1.jpg")),
                    runtime: None,
                }];
                Ok(Some((season, episodes)))
            }
        }

        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let queue_store = Arc::new(engine::MockQueueStore::new());
        let hydrator = MultiSeasonHydrator;
        let mut backoff = Duration::from_millis(100);
        let mut failures = 0u32;

        // 1. Execute show hydration with queue store
        let res = execute_hydration_with_queue(
            "multi-show-1",
            &*detail_store,
            &hydrator,
            Some(&*queue_store),
            50,
            &mut backoff,
            &mut failures,
            Duration::from_millis(100),
            Duration::from_secs(5),
        )
        .await
        .expect("execute show hydration");

        assert_eq!(res, Some("multi-show-1".to_string()));

        // Verify tmdb_jobs queue has season jobs for seasons in reverse order
        let claimed_seasons = queue_store.claim_tmdb_jobs(10, 60).await.expect("claim season jobs");
        assert_eq!(claimed_seasons.len(), 2);
        assert_eq!(claimed_seasons[0].job_type, "season");
        assert_eq!(claimed_seasons[0].season_number, 2); // Season 2 has higher priority
        assert_eq!(claimed_seasons[1].job_type, "season");
        assert_eq!(claimed_seasons[1].season_number, 1);

        // Verify image_jobs queue received the episode still
        let claimed_images = queue_store.claim_image_jobs(10, 60).await.expect("claim image jobs");
        assert_eq!(claimed_images.len(), 1);
        assert_eq!(claimed_images[0].image_type, "still");
        assert_eq!(claimed_images[0].image_url, "/still_s2_e1.jpg");

        // 2. Execute season hydration for season 1
        let season_res = execute_season_hydration(
            "multi-show-1",
            1,
            &*detail_store,
            &hydrator,
            Some(&*queue_store),
            20,
            &mut backoff,
            &mut failures,
            Duration::from_millis(100),
            Duration::from_secs(5),
        )
        .await
        .expect("execute season hydration");

        assert_eq!(season_res, Some("multi-show-1".to_string()));

        // Verify still for season 1 episode was dropped into image_jobs
        let claimed_s1_images = queue_store.claim_image_jobs(10, 60).await.expect("claim image jobs");
        assert_eq!(claimed_s1_images.len(), 1);
        assert_eq!(claimed_s1_images[0].image_type, "still");
        assert_eq!(claimed_s1_images[0].image_url, "/still_s1_e1.jpg");
    }
}
