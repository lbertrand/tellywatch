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
