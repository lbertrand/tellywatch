use axum::body::Body;
use axum::http::{Request, StatusCode};
use backend::create_router;
use backend::routes::CatalogStatusResponse;
use backend::state::ServerState;
use engine::traits::{CatalogStore, ImageCacheStore};
use engine::StorageEngine;
use http_body_util::BodyExt;
use shared::models::{CatalogSyncMetadata, ShowSearchResult, SyncOutcome};
use std::sync::Arc;
use tower::ServiceExt;

mod when_searching_shows {
    use super::*;

    mod given_catalog_with_matching_shows {
        use super::*;

        #[tokio::test]
        async fn returns_200_ok_with_matching_results() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_search.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let shows = vec![ShowSearchResult {
                id: "show_doctor_who".into(),
                title: "Doctor Who".into(),
                release_year: Some(2005),
                overview: Some("The Doctor travels through time and space in the TARDIS.".into()),
                poster_url: Some("https://example.com/dw.jpg".into()),
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            }];
            sqlite_engine.upsert_shows(&shows).await.unwrap();

            let state =
                ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/search?q=Doctor")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let results: Vec<ShowSearchResult> = serde_json::from_slice(&body).unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].title, "Doctor Who");
        }

        #[tokio::test]
        async fn returns_empty_array_for_empty_query() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_empty_q.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let state =
                ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/search?q=")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let results: Vec<ShowSearchResult> = serde_json::from_slice(&body).unwrap();
            assert!(results.is_empty());
        }

        #[tokio::test]
        async fn sub_10ms_search_returns_immediately_while_background_task_enriches() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_search_10ms.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters_route");
            let image_store = Arc::new(engine::cache::LocalImageStore::new(&cache_dir));

            // Set up mock image server with 300ms network delay
            let app_mock = axum::Router::new().route(
                "/images/{filename}",
                axum::routing::get(|| async {
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                    (
                        [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                        vec![0xFF, 0xD8, 0xFF, 0xE0],
                    )
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let mock_server = tokio::spawn(async move {
                axum::serve(listener, app_mock).await.unwrap();
            });

            sqlite_engine
                .upsert_shows(&[ShowSearchResult {
                    id: "fast_1".into(),
                    title: "Fast Sherlock".into(),
                    release_year: Some(2010),
                    overview: Some("Detective".into()),
                    poster_url: Some(format!("http://{addr}/images/fast_1.jpg")),
                    provider_ids: vec!["bbc_iplayer".into()],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let prefetcher = Arc::new(engine::tmdb::prefetch::TmdbPrefetcher::new());
            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine.clone())
                .with_image_store(image_store.clone())
                .with_catalog_enricher(prefetcher);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/search?q=Sherlock")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let start = std::time::Instant::now();
            let response = app.oneshot(request).await.unwrap();
            let elapsed = start.elapsed();

            assert_eq!(response.status(), StatusCode::OK);
            assert!(
                elapsed < std::time::Duration::from_millis(50),
                "Search must return immediately (<50ms, typically <10ms) without waiting for 300ms remote download, took {:?}",
                elapsed
            );

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let results: Vec<ShowSearchResult> = serde_json::from_slice(&body).unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].title, "Fast Sherlock");

            // Wait for background async task to save artwork
            let mut cached = false;
            for _ in 0..50 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                if image_store.has_poster("fast_1.jpg").await.unwrap() {
                    cached = true;
                    break;
                }
            }
            assert!(
                cached,
                "Poster must be cached asynchronously by background task"
            );

            mock_server.abort();
        }

        #[tokio::test]
        async fn returns_empty_array_when_no_query_param() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_no_param.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let state =
                ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/search")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let results: Vec<ShowSearchResult> = serde_json::from_slice(&body).unwrap();
            assert!(results.is_empty());
        }

        #[tokio::test]
        async fn returns_empty_array_when_no_match() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_no_match.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let state =
                ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/search?q=NonexistentSeries12345")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let results: Vec<ShowSearchResult> = serde_json::from_slice(&body).unwrap();
            assert!(results.is_empty());
        }
    }
}

mod when_getting_catalog_status {
    use super::*;

    mod given_initialized_backend {
        use super::*;

        #[tokio::test]
        async fn returns_200_ok_with_stats_and_metadata() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_status.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let shows = vec![ShowSearchResult {
                id: "show_sherlock".into(),
                title: "Sherlock".into(),
                release_year: Some(2010),
                overview: Some("Modern Baker Street detective".into()),
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            }];
            sqlite_engine.upsert_shows(&shows).await.unwrap();

            let metadata = CatalogSyncMetadata {
                last_synced_at: "2026-09-16T12:00:00Z".into(),
                outcome: SyncOutcome::Success,
                total_synced: 1,
            };
            sqlite_engine.set_sync_metadata(&metadata).await.unwrap();

            let state =
                ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let status: CatalogStatusResponse = serde_json::from_slice(&body).unwrap();
            assert_eq!(status.total_shows, 1);
            assert_eq!(
                status.last_synced_at.as_deref(),
                Some("2026-09-16T12:00:00Z")
            );
            assert!(status.sync_metadata.is_some());
            let meta = status.sync_metadata.unwrap();
            assert_eq!(meta.outcome, SyncOutcome::Success);
            assert_eq!(meta.total_synced, 1);
            assert_eq!(status.worker_lanes.len(), 3);
            assert_eq!(status.worker_lanes[0].name, "Metadata");
            assert_eq!(status.worker_lanes[1].name, "Images");
            assert_eq!(status.worker_lanes[2].name, "Episodes");
        }

        #[tokio::test]
        async fn returns_200_ok_for_empty_catalog() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_status_empty.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let state =
                ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let status: CatalogStatusResponse = serde_json::from_slice(&body).unwrap();
            assert_eq!(status.total_shows, 0);
            assert!(status.last_synced_at.is_none());
            assert!(status.sync_metadata.is_none());
            assert_eq!(status.worker_lanes.len(), 3);
            assert_eq!(status.worker_lanes[0].name, "Metadata");
            assert_eq!(status.worker_lanes[1].name, "Images");
            assert_eq!(status.worker_lanes[2].name, "Episodes");
        }

        #[tokio::test]
        async fn returns_tri_metric_worker_lanes_with_active_coordinator() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_status_tri_metric.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let (_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            let detail_store = Arc::new(engine::MockShowDetailStore::new());
            let catalog_store = sqlite_engine.clone();
            let image_store = Arc::new(engine::cache::MockImageStore::new());
            let hydrator = Arc::new(engine::TmdbClient::new());
            let enricher = Arc::new(engine::MockCatalogEnricher::new());

            let coordinator = Arc::new(backend::WorkerCoordinator::new(
                detail_store,
                catalog_store,
                image_store,
                hydrator,
                enricher,
                priority_rx,
            ));

            coordinator.telemetry().metadata.record_processed(15);
            coordinator.telemetry().metadata.set_state("active");
            coordinator.telemetry().images.record_processed(7);
            coordinator.telemetry().images.set_state("idle");
            coordinator.telemetry().episodes.record_processed(3);
            coordinator.telemetry().episodes.set_throttled(true);

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine)
                .with_coordinator(coordinator);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let status: CatalogStatusResponse = serde_json::from_slice(&body).unwrap();
            assert_eq!(status.worker_lanes.len(), 3);

            let meta = &status.worker_lanes[0];
            assert_eq!(meta.name, "Metadata");
            assert_eq!(meta.state, "active");
            assert_eq!(meta.processed_count, 15);
            assert_eq!(meta.error_count, 0);
            assert!(!meta.is_throttled);

            let img = &status.worker_lanes[1];
            assert_eq!(img.name, "Images");
            assert_eq!(img.state, "idle");
            assert_eq!(img.processed_count, 7);
            assert_eq!(img.error_count, 0);
            assert!(!img.is_throttled);

            let ep = &status.worker_lanes[2];
            assert_eq!(ep.name, "Episodes");
            assert_eq!(ep.state, "throttled");
            assert_eq!(ep.processed_count, 3);
            assert!(ep.is_throttled);
        }
    }
}

mod when_syncing_catalog {
    use super::*;
    use engine::MockTmdbSeeder;

    mod given_manual_sync_request {
        use super::*;

        #[tokio::test]
        async fn triggers_synchronization_and_returns_200_ok() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_sync.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let mock_seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Success));

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine)
                .with_tmdb_seeder(mock_seeder.clone());
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/catalog/sync?force=true")
                .method("POST")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(json["status"], "ok");
            assert_eq!(json["outcome"], "success");
            assert_eq!(mock_seeder.call_count(), 1);
        }

        #[tokio::test]
        async fn defaults_force_to_false_when_omitted() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_sync_default.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let mock_seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Success));

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine)
                .with_tmdb_seeder(mock_seeder.clone());
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/catalog/sync")
                .method("POST")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(mock_seeder.call_count(), 1);
        }

        #[tokio::test]
        async fn returns_409_conflict_when_sync_already_in_progress() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_sync_conflict.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let mock_seeder = Arc::new(MockTmdbSeeder::new().with_syncing(true));

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine)
                .with_tmdb_seeder(mock_seeder.clone());
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/catalog/sync")
                .method("POST")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::CONFLICT);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let err_msg = String::from_utf8_lossy(&body);
            assert!(err_msg.contains("already in progress"));
        }

        #[tokio::test]
        async fn get_catalog_status_reflects_active_is_syncing_state() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_catalog_status_syncing.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let mock_seeder = Arc::new(MockTmdbSeeder::new().with_syncing(true));

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine)
                .with_tmdb_seeder(mock_seeder);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let status: CatalogStatusResponse = serde_json::from_slice(&body).unwrap();
            assert!(status.is_syncing);
        }
    }
}

mod when_concurrency_mounting_and_closed_loop_assembled {
    use super::*;
    use backend::{spawn_tmdb_seeder_worker, TellywatchApp};
    use engine::{MockTmdbSeeder, TmdbExportSeeder};

    mod given_sqlite_engine_under_concurrent_write_lock {
        use super::*;

        #[tokio::test]
        async fn sqlite_busy_timeout_resilience_allows_reads_and_writes_to_succeed_without_locking_error(
        ) {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_busy_timeout_assembly.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            // Insert initial show
            sqlite_engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_busy_1".into(),
                    title: "Busy Line of Duty".into(),
                    release_year: Some(2012),
                    overview: Some("Police corruption drama".into()),
                    poster_url: None,
                    provider_ids: vec!["bbc_iplayer".into()],
                    popularity: Some(88.5),
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine.clone());
            let app = TellywatchApp::new(state);
            let router = app.into_router();

            // Hold an exclusive write lock on SQLite for 350ms
            let pool = sqlite_engine.pool().await.unwrap();
            let pool_clone = pool.clone();
            let lock_task = tokio::spawn(async move {
                let mut tx = pool_clone.begin().await.unwrap();
                sqlx::query("INSERT INTO shows (id, title) VALUES ('lock_holder', 'Holding Lock')")
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                tokio::time::sleep(tokio::time::Duration::from_millis(350)).await;
                tx.commit().await.unwrap();
            });

            // Brief pause to ensure the transaction lock is established
            tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

            // WHEN a query attempts to read or status is requested during the lock
            let request = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = router.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let status: CatalogStatusResponse = serde_json::from_slice(&body).unwrap();
            // Shows must be at least 1, and request completed without database locked error
            assert!(status.total_shows >= 1);

            lock_task.await.unwrap();
        }
    }

    mod given_background_sync_actively_running {
        use super::*;

        #[tokio::test]
        async fn concurrent_sync_returns_409_conflict_without_database_locked_error() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_concurrent_sync_rejection.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let mock_seeder = Arc::new(MockTmdbSeeder::new().with_syncing(true));

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine.clone())
                .with_tmdb_seeder(mock_seeder.clone());
            let app = TellywatchApp::new(state);
            let router = app.into_router();

            // WHEN user sends POST /api/v1/catalog/sync while background sync is running
            let request = Request::builder()
                .uri("/api/v1/catalog/sync")
                .method("POST")
                .body(Body::empty())
                .unwrap();

            let response = router.oneshot(request).await.unwrap();

            // THEN the backend SHALL return HTTP 409 Conflict with an explanatory outcome message without throwing a database locked error
            assert_eq!(response.status(), StatusCode::CONFLICT);
            let body = response.into_body().collect().await.unwrap().to_bytes();
            let err_msg = String::from_utf8_lossy(&body);
            assert!(
                err_msg.contains("already in progress"),
                "Expected conflict message, got: {err_msg}"
            );
        }

        #[tokio::test]
        async fn seeder_worker_mount_shares_atomic_sync_flag_across_http_state_and_background_task()
        {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_lifecycle_assembly.db");
            let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            // Set up a mock HTTP server with channels to synchronize background download execution
            let (req_started_tx, mut req_started_rx) = tokio::sync::mpsc::channel::<()>(1);
            let (release_resp_tx, release_resp_rx) = tokio::sync::oneshot::channel::<()>();
            let release_resp_rx = Arc::new(tokio::sync::Mutex::new(Some(release_resp_rx)));

            let app_mock = axum::Router::new().fallback({
                let req_started_tx = req_started_tx.clone();
                let release_resp_rx = release_resp_rx.clone();
                move || {
                    let req_started_tx = req_started_tx.clone();
                    let release_resp_rx = release_resp_rx.clone();
                    async move {
                        let _ = req_started_tx.send(()).await;
                        if let Some(rx) = release_resp_rx.lock().await.take() {
                            let _ = rx.await;
                        }
                        (
                            StatusCode::OK,
                            "{\"id\":1001,\"name\":\"Slow Horses\",\"popularity\":95.0}\n",
                        )
                    }
                }
            });

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let mock_server = tokio::spawn(async move {
                axum::serve(listener, app_mock).await.unwrap();
            });

            let real_seeder =
                Arc::new(TmdbExportSeeder::new().with_base_url(format!("http://{addr}")));

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine.clone())
                .with_tmdb_seeder(real_seeder.clone());

            let app = TellywatchApp::new(state);

            // 1. Verify before sync: observable HTTP state reports is_syncing = false
            let router_initial = app.clone().into_router();
            let request = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let response = router_initial.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = response.into_body().collect().await.unwrap().to_bytes();
            let status: CatalogStatusResponse = serde_json::from_slice(&body).unwrap();
            assert!(
                !status.is_syncing,
                "is_syncing must be false before worker starts"
            );

            // 2. Spawn the background worker with the real seeder and storage engine
            let handle = spawn_tmdb_seeder_worker(real_seeder.clone(), sqlite_engine.clone());

            // 3. Await worker establishing connection with the mock HTTP server (in-flight sync)
            req_started_rx
                .recv()
                .await
                .expect("Worker must issue HTTP request to mock seeder endpoint");

            // 4. While worker is actively syncing: observable HTTP state reports is_syncing = true
            let router_during = app.clone().into_router();
            let request_during = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let response_during = router_during.oneshot(request_during).await.unwrap();
            assert_eq!(response_during.status(), StatusCode::OK);
            let body_during = response_during
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes();
            let status_during: CatalogStatusResponse =
                serde_json::from_slice(&body_during).unwrap();
            assert!(
                status_during.is_syncing,
                "GET /api/v1/catalog/status must report is_syncing: true while worker is running"
            );

            // 5. While worker is actively syncing: concurrent POST /api/v1/catalog/sync returns 409 Conflict
            let router_conflict = app.clone().into_router();
            let request_conflict = Request::builder()
                .uri("/api/v1/catalog/sync")
                .method("POST")
                .body(Body::empty())
                .unwrap();
            let response_conflict = router_conflict.oneshot(request_conflict).await.unwrap();
            assert_eq!(
                response_conflict.status(),
                StatusCode::CONFLICT,
                "POST /api/v1/catalog/sync must return 409 Conflict during active background sync"
            );

            // 6. Release the HTTP mock server to return snapshot payload and await worker completion
            let _ = release_resp_tx.send(());
            handle.await.unwrap();

            // 7. Verify after completion: observable HTTP state reports is_syncing = false and catalog updated
            let router_after = app.into_router();
            let request_after = Request::builder()
                .uri("/api/v1/catalog/status")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let response_after = router_after.oneshot(request_after).await.unwrap();
            assert_eq!(response_after.status(), StatusCode::OK);
            let body_after = response_after
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes();
            let status_after: CatalogStatusResponse = serde_json::from_slice(&body_after).unwrap();
            assert!(
                !status_after.is_syncing,
                "GET /api/v1/catalog/status must report is_syncing: false after worker completes"
            );
            assert_eq!(
                status_after.total_shows, 1,
                "Catalog status must reflect total shows synced into SQLite"
            );

            mock_server.abort();
        }
    }
}

mod when_getting_show_by_id {
    use super::*;

    #[tokio::test]
    async fn returns_200_ok_with_complete_show_metadata() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_get_show.db");
        let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
        sqlite_engine.initialize().await.unwrap();

        let show = ShowSearchResult {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            release_year: Some(2022),
            overview: Some(
                "Slough House is a dumping ground for British intelligence misfits.".into(),
            ),
            poster_url: Some("/api/v1/images/posters/slow_horses.jpg".into()),
            provider_ids: vec!["apple_tv_plus".into()],
            popularity: Some(125.4),
            imdb_id: None,
            tvdb_id: None,
        };
        sqlite_engine.upsert_shows(&[show]).await.unwrap();

        let state =
            ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/shows/slow-horses")
            .method("GET")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let retrieved: ShowSearchResult = serde_json::from_slice(&body).unwrap();
        assert_eq!(retrieved.id, "slow-horses");
        assert_eq!(retrieved.title, "Slow Horses");
        assert_eq!(retrieved.release_year, Some(2022));
        assert_eq!(
            retrieved.overview.as_deref(),
            Some("Slough House is a dumping ground for British intelligence misfits.")
        );
        assert_eq!(
            retrieved.poster_url.as_deref(),
            Some("/api/v1/images/posters/slow_horses.jpg")
        );
        assert_eq!(retrieved.provider_ids, vec!["apple_tv_plus"]);
        assert_eq!(retrieved.popularity, Some(125.4));
    }

    #[tokio::test]
    async fn returns_404_not_found_for_missing_show() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_get_missing_show.db");
        let sqlite_engine = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
        sqlite_engine.initialize().await.unwrap();

        let state =
            ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/shows/nonexistent-show-id")
            .method("GET")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
