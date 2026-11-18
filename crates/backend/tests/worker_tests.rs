use std::sync::Arc;

use async_trait::async_trait;
use backend::worker::*;
use engine::traits::CatalogStore;
use engine::{MockCatalogStore, MockTmdbSeeder};
use shared::models::EngineError;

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
async fn recurring_seeder_worker_runs_immediately_and_retriggers_on_interval() {
    let seeder = Arc::new(MockTmdbSeeder::new());
    let store = Arc::new(MockCatalogStore::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let handle = spawn_recurring_tmdb_seeder_worker(
        seeder.clone(),
        store,
        std::time::Duration::from_millis(50),
        shutdown_rx,
    );

    // Initial sync runs immediately on startup
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    assert!(seeder.call_count() >= 1);

    // Retriggers after interval ticks
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(seeder.call_count() >= 2);

    // Shutdown signal stops the recurring loop
    let _ = shutdown_tx.send(true);
    let outcome = tokio::time::timeout(std::time::Duration::from_millis(200), handle).await;
    assert!(outcome.is_ok());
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
async fn coordinator_worker_concurrency_bounds_and_configuration() {
    let (_tx, rx) = tokio::sync::mpsc::channel(1);
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let hydrator = Arc::new(engine::TmdbClient::new());

    let coordinator =
        WorkerCoordinator::new(detail_store.clone(), catalog_store.clone(), hydrator, rx)
            .with_worker_concurrency(32);

    assert_eq!(coordinator.worker_concurrency(), 16);

    let (_tx2, rx2) = tokio::sync::mpsc::channel(1);
    let coordinator2 = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        Arc::new(engine::TmdbClient::new()),
        rx2,
    )
    .with_worker_concurrency(0);

    assert_eq!(coordinator2.worker_concurrency(), 1);
}

#[tokio::test]
async fn server_state_paired_priority_channel_delivers_to_coordinator() {
    let detail_store = Arc::new(engine::MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let hydrated = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hydrator = Arc::new(FastHydrator {
        hydrated: hydrated.clone(),
    });

    let (state, priority_rx) =
        backend::ServerState::with_engine(Arc::new(engine::MockStorageEngine::new()))
            .with_paired_priority_channel(10);

    let mut coordinator =
        WorkerCoordinator::new(detail_store, catalog_store, hydrator, priority_rx);

    state
        .priority_tx
        .send("show-paired-123".to_string())
        .await
        .unwrap();

    let outcome = coordinator.run_cycle().await.unwrap();
    assert_eq!(
        outcome,
        CycleOutcome::Priority("show-paired-123".to_string())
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
            id: "show-fail-sweep".to_string(),
            title: "Failing Show".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();
    let hydrator = Arc::new(FailingHydrator);

    let mut coordinator = WorkerCoordinator::new(detail_store, catalog_store, hydrator, rx);

    // When running a cycle that hits FailingHydrator in background sweep
    let res = coordinator.run_cycle().await;
    assert!(res.is_err());

    let telemetry = coordinator.get_telemetry();
    let cat = &telemetry[0];
    assert_eq!(cat.name, "Catalog Data");
    assert_eq!(cat.state, "error");
    assert_eq!(cat.error_count, 1);
}

mod bdd_dynamic_tmdb_api_key_and_unified_hydration {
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
    async fn given_unhydrated_shows_in_sqlite_when_background_sweeps_then_hydrates_metadata_and_episodes_in_one_call(
    ) {
        use engine::StorageEngine;

        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("sweep_test.db");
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
        let (initial_detail_count,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM show_details WHERE show_id = '999'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            initial_detail_count, 0,
            "Initial show must have no rich details"
        );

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
            Arc::new(UnifiedMockHydrator),
            priority_rx,
        )
        .with_worker_concurrency(4);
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

        let after_row: (Option<String>,) =
            sqlx::query_as("SELECT overview FROM shows WHERE id = '999'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(after_row.0, Some("Rich Overview".to_string()));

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
    async fn given_show_with_metadata_but_missing_episodes_when_background_sweeps_then_hydrates_episodes(
    ) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("sweep_episodes_test.db");
        let sqlite_engine = Arc::new(engine::SqliteEngine::new(db_path));
        sqlite_engine.initialize().await.unwrap();

        // Show missing rich metadata and episodes
        let pool = sqlite_engine.pool().await.unwrap();
        sqlx::query(
            r#"INSERT INTO shows (id, title, popularity)
               VALUES ('show_missing_episodes', 'Has Meta No Ep', 90.0)"#,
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
                    overview: Some("Now has overview".to_string()),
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
            Arc::new(EpMockHydrator),
            priority_rx,
        )
        .with_worker_concurrency(4);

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

        let ep_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM episodes WHERE show_id = 'show_missing_episodes'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(ep_count.0, 2, "episodes must be hydrated");

        // Now get_shows_needing_hydration should return empty
        let needing_after = sqlite_engine.get_shows_needing_hydration(10).await.unwrap();
        assert!(
            needing_after.is_empty(),
            "Hydrated show must no longer need hydration"
        );
    }

    #[tokio::test]
    async fn given_401_unauthorized_when_background_sweeps_then_logs_error_and_backs_off_without_crashing(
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
            Arc::new(AuthFailingHydrator),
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

mod bdd_unified_catalog_data_telemetry {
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
                    overview: Some("Hydrated Overview".to_string()),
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
    async fn given_show_hydrated_in_background_sweep_when_execute_hydration_completes_then_unified_catalog_data_counter_increments(
    ) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("sweep_unified_test.db");
        let sqlite_engine = Arc::new(engine::SqliteEngine::new(db_path));
        sqlite_engine.initialize().await.unwrap();

        sqlite_engine
            .upsert_shows(&[shared::models::ShowSearchResult {
                id: "show-sweep".to_string(),
                title: "background sweep Show".to_string(),
                ..Default::default()
            }])
            .await
            .unwrap();

        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);
        let coordinator = WorkerCoordinator::new(
            sqlite_engine.clone(),
            sqlite_engine.clone(),
            Arc::new(SuccessMockHydrator),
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
    async fn given_show_hydrated_in_priority_when_execute_hydration_completes_then_unified_catalog_data_counter_increments(
    ) {
        let catalog_store = Arc::new(MockCatalogStore::new());
        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
        let coordinator = WorkerCoordinator::new(
            detail_store,
            catalog_store,
            Arc::new(SuccessMockHydrator),
            priority_rx,
        );
        let telemetry = coordinator.telemetry();
        let handle = coordinator.clone().spawn();

        priority_tx.send("show-priority".to_string()).await.unwrap();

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
            Arc::new(SuccessMockHydrator),
            priority_rx,
        );

        let telemetry_list = coordinator.get_telemetry();
        assert_eq!(
            telemetry_list.len(),
            1,
            "Telemetry should contain exactly 1 unified stream: Catalog Data"
        );
        assert_eq!(telemetry_list[0].name, "Catalog Data");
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
    async fn given_24h_timer_trigger_when_delta_sweeper_runs_then_flags_shows_and_rehydrates() {
        let catalog_store = Arc::new(MockCatalogStore::new());
        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(1);

        let provider = Arc::new(MockDeltaChangesProvider {
            changed: vec!["tmdb-delta-100".to_string()],
        });

        let coordinator = WorkerCoordinator::new(
            detail_store.clone(),
            catalog_store,
            Arc::new(DeltaTestHydrator),
            priority_rx,
        )
        .with_changes_provider(provider)
        .with_delta_sweep_interval(Duration::from_millis(15));

        let handle = spawn_worker_coordinator(coordinator.clone());

        // Wait for delta sweeper to flag and priority to re-hydrate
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
            "priority must rehydrate show flagged by automated delta sweeper"
        );
    }

    #[tokio::test]
    async fn given_show_in_tmdb_jobs_queue_when_coordinator_cycles_then_hydrates_and_completes_job()
    {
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
            Arc::new(DeltaTestHydrator),
            priority_rx,
        )
        .with_queue_store(queue_store.clone());

        let outcome = coordinator
            .run_cycle()
            .await
            .expect("run coordination cycle");
        assert!(
            matches!(outcome, CycleOutcome::Priority(ref id) if id == "tmdb-queued-show-42"),
            "Expected Priority for queued job, got {:?}",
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
        assert!(
            detail.is_some(),
            "Hydrated show must be saved in detail store"
        );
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
        use backend::worker::delta::sweep_delta_changes_with_queue;
        use engine::traits::QueueStore;

        let detail_store = Arc::new(engine::MockShowDetailStore::new());
        let queue_store = Arc::new(engine::MockQueueStore::new());
        let provider = Arc::new(MockDeltaChangesProvider {
            changed: vec!["tmdb-delta-show-99".to_string()],
        });

        let changed =
            sweep_delta_changes_with_queue(&*detail_store, &*provider, Some(&*queue_store))
                .await
                .expect("sweep delta changes");

        assert_eq!(changed, vec!["tmdb-delta-show-99"]);

        // Verify the show was enqueued into tmdb_jobs
        let claimed = queue_store
            .claim_tmdb_jobs(1, 60)
            .await
            .expect("claim jobs");
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].show_id, "tmdb-delta-show-99");
        assert_eq!(claimed[0].priority, 10);
    }

    #[tokio::test]
    async fn given_show_hydration_with_queue_store_then_enqueues_season_jobs() {
        use backend::worker::pool::{execute_hydration_with_queue, execute_season_hydration};
        use engine::traits::QueueStore;

        struct MultiSeasonHydrator;
        #[async_trait]
        impl engine::traits::RichShowHydrator for MultiSeasonHydrator {
            async fn fetch_unified_show_detail(
                &self,
                show_id: &str,
            ) -> Result<engine::tmdb::details::RichHydrationOutcome, shared::models::EngineError>
            {
                let detail = shared::models::RichShowDetail {
                    id: show_id.to_string(),
                    title: "Multi Season Show".to_string(),
                    popularity: Some(85.0),
                    poster_url: Some(
                        "https://image.tmdb.org/t/p/w500/multi_poster.jpg".to_string(),
                    ),
                    backdrop_url: Some(
                        "https://image.tmdb.org/t/p/w1280/multi_backdrop.jpg".to_string(),
                    ),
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
            ) -> Result<
                Option<(
                    shared::models::SeasonSummary,
                    Vec<shared::models::EpisodeRecord>,
                )>,
                shared::models::EngineError,
            > {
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
        let claimed_seasons = queue_store
            .claim_tmdb_jobs(10, 60)
            .await
            .expect("claim season jobs");
        assert_eq!(claimed_seasons.len(), 2);
        assert_eq!(claimed_seasons[0].job_type, "season");
        assert_eq!(claimed_seasons[0].season_number, 2);
        assert_eq!(claimed_seasons[1].job_type, "season");
        assert_eq!(claimed_seasons[1].season_number, 1);

        // 2. Execute season hydration for season 1
        let season_res = execute_season_hydration(
            "multi-show-1",
            1,
            &*detail_store,
            &hydrator,
            &mut backoff,
            &mut failures,
            Duration::from_millis(100),
            Duration::from_secs(5),
        )
        .await
        .expect("execute season hydration");

        assert_eq!(season_res, Some("multi-show-1".to_string()));
    }
}
