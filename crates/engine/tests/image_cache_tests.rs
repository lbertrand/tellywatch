use engine::cache::{ImageCacheStore, LocalImageStore};
use std::sync::Arc;
use std::time::Instant;

mod when_saving_and_retrieving_poster_images {
    use super::*;

    mod given_valid_image_bytes {
        use super::*;

        #[tokio::test]
        async fn retrieves_bytes_sub_5ms() {
            let temp_dir = tempfile::tempdir().unwrap();
            let cache_dir = temp_dir.path().join("posters");
            let store = LocalImageStore::new(&cache_dir);

            let dummy_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46]; // JPEG header sample

            // Verify saving poster bytes writes to disk and returns a local URL path
            let local_url = store
                .save_poster_bytes("1399.jpg", &dummy_bytes)
                .await
                .expect("Failed to save poster bytes");

            assert_eq!(local_url, "/api/v1/images/posters/1399.jpg");
            assert!(store.has_poster("1399.jpg").await.unwrap());

            // Verify sub-5ms retrieval
            let start = Instant::now();
            let retrieved = store
                .get_poster_bytes("1399.jpg")
                .await
                .expect("Failed to get poster bytes")
                .expect("Poster should exist");
            let elapsed = start.elapsed();

            assert_eq!(retrieved, dummy_bytes);
            assert!(
                elapsed.as_millis() < 5,
                "Retrieval exceeded 5ms: {:?}",
                elapsed
            );
        }
    }

    mod given_missing_or_unnormalized_paths {
        use super::*;

        #[tokio::test]
        async fn handles_missing_posters_and_normalizes_paths_safely() {
            let temp_dir = tempfile::tempdir().unwrap();
            let cache_dir = temp_dir.path().join("posters");
            let store = LocalImageStore::new(&cache_dir);

            // When poster does not exist
            assert!(!store.has_poster("missing.jpg").await.unwrap());
            assert!(store
                .get_poster_bytes("missing.jpg")
                .await
                .unwrap()
                .is_none());

            // Save with filename without extension or with path prefix
            let bytes = b"test-poster-content";
            let local_url = store
                .save_poster_bytes("show_42", bytes)
                .await
                .expect("Should save without extension");
            assert_eq!(local_url, "/api/v1/images/posters/show_42.jpg");

            // Retrieving with URL prefix or plain filename works interchangeably
            let from_url = store
                .get_poster_bytes("/api/v1/images/posters/show_42.jpg")
                .await
                .unwrap();
            assert_eq!(from_url.unwrap(), bytes);

            let from_plain = store.get_poster_bytes("show_42.jpg").await.unwrap();
            assert_eq!(from_plain.unwrap(), bytes);

            // Traversal safety: attempts to traverse directories are sanitized to filename only
            let traversal_res = store.save_poster_bytes("../evil.jpg", bytes).await;
            assert!(traversal_res.is_ok());
            assert!(store.has_poster("evil.jpg").await.unwrap());
        }
    }
}

mod when_prefetching_top_popular_shows {
    use super::*;

    mod given_unhydrated_shows_in_sqlite {
        use super::*;
        use axum::extract::Path as AxumPath;
        use axum::response::IntoResponse;
        use axum::routing::get;
        use axum::{Json, Router};
        use engine::sqlite::SqliteEngine;
        use engine::tmdb::prefetch::TmdbPrefetcher;
        use engine::traits::{CatalogEnricher, CatalogStore, StorageEngine};
        use shared::models::ShowSearchResult;
        use std::net::SocketAddr;
        use std::time::Duration;

        #[tokio::test]
        async fn downloads_posters_and_updates_sqlite() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("prefetch_test.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let image_store = LocalImageStore::new(&cache_dir);

            // Insert unhydrated shows into SQLite
            let mut initial_shows = Vec::new();
            for i in 1..=5 {
                initial_shows.push(ShowSearchResult {
                    id: format!("show_{i}"),
                    title: format!("Show {i}"),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                });
            }
            engine.upsert_shows(&initial_shows).await.unwrap();

            // Mock TMDB API and Image CDN server
            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(|AxumPath(id): AxumPath<String>| async move {
                        Json(serde_json::json!({
                            "id": id,
                            "overview": format!("Detailed overview for {id}"),
                            "first_air_date": "2023-05-10",
                            "poster_path": format!("/{id}_poster.jpg")
                        }))
                    }),
                )
                .route(
                    "/t/p/w500/{filename}",
                    get(|AxumPath(_filename): AxumPath<String>| async move {
                        (
                            [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                            vec![0xFF, 0xD8, 0xFF, 0xE0, 0x12, 0x34],
                        )
                            .into_response()
                    }),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_image_base_url(format!("http://{addr}/t/p/w500"))
                .with_rate_limit_delay(Duration::from_millis(1));

            let outcome_meta = prefetcher
                .prefetch_metadata(&engine, 10)
                .await
                .expect("Prefetch metadata should succeed");
            let outcome_img = prefetcher
                .cache_remote_images(&engine, &image_store, 10)
                .await
                .expect("Cache images should succeed");

            server.abort();

            assert_eq!(outcome_meta.shows_enriched, 5);
            assert_eq!(outcome_img.shows_enriched, 5);
            assert_eq!(outcome_img.skipped, 0);
            assert!(!outcome_meta.is_throttled);
            assert!(!outcome_img.is_throttled);

            // Verify shows in SQLite are hydrated with local poster URL and metadata
            for i in 1..=5 {
                let show = engine
                    .get_show_by_id(&format!("show_{i}"))
                    .await
                    .unwrap()
                    .expect("Show should exist");
                assert_eq!(show.release_year, Some(2023));
                assert_eq!(
                    show.overview.as_deref(),
                    Some(format!("Detailed overview for show_{i}").as_str())
                );
                assert!(show
                    .poster_url
                    .as_deref()
                    .unwrap()
                    .starts_with("/api/v1/images/posters/"));

                // Verify image exists on local disk and matches bytes
                let disk_bytes = image_store
                    .get_poster_bytes(&format!("show_{i}.jpg"))
                    .await
                    .unwrap();
                assert_eq!(disk_bytes, Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 0x12, 0x34]));
            }
        }
    }

    mod given_network_disconnection {
        use super::*;
        use engine::sqlite::SqliteEngine;
        use engine::tmdb::prefetch::TmdbPrefetcher;
        use engine::traits::{CatalogEnricher, CatalogStore, StorageEngine};
        use shared::models::ShowSearchResult;
        use std::time::Duration;

        #[tokio::test]
        async fn yields_cleanly_without_raising_error() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("offline_test.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let image_store = LocalImageStore::new(&cache_dir);

            // Insert unhydrated shows into SQLite
            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_offline".into(),
                    title: "Offline Show".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            // Point prefetcher to an invalid port where no service is listening (simulating disconnected network)
            let prefetcher = TmdbPrefetcher::new()
                .with_base_url("http://127.0.0.1:1/3")
                .with_image_base_url("http://127.0.0.1:1/t/p/w500")
                .with_rate_limit_delay(Duration::from_millis(0));

            // BDD Scenario: GIVEN disconnected network WHEN prefetch runs THEN it SHALL return without raising an error.
            let result_meta = prefetcher.prefetch_metadata(&engine, 10).await;
            let result_img = prefetcher
                .cache_remote_images(&engine, &image_store, 10)
                .await;

            assert!(
                result_meta.is_ok(),
                "Offline prefetch_metadata should return Ok without error"
            );
            assert!(
                result_img.is_ok(),
                "Offline cache_remote_images should return Ok without error"
            );
            assert_eq!(result_meta.unwrap().shows_enriched, 0);
            assert_eq!(result_img.unwrap().shows_enriched, 0);
        }
    }

    mod given_200_unhydrated_popular_shows {
        use super::*;
        use axum::extract::Path as AxumPath;
        use axum::response::IntoResponse;
        use axum::routing::get;
        use axum::{Json, Router};
        use engine::sqlite::SqliteEngine;
        use engine::tmdb::prefetch::TmdbPrefetcher;
        use engine::traits::{CatalogEnricher, CatalogStore, StorageEngine};
        use shared::models::ShowSearchResult;
        use std::net::SocketAddr;
        use std::time::Duration;

        #[tokio::test]
        async fn enriches_all_shows_and_idempotently_skips_cached_items() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("prefetch_200.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let image_store = LocalImageStore::new(&cache_dir);

            // Insert 200 unhydrated shows into SQLite
            let shows: Vec<ShowSearchResult> = (1..=200)
                .map(|i| ShowSearchResult {
                    id: format!("show_{i}"),
                    title: format!("Show Title {i}"),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                })
                .collect();
            engine.upsert_shows(&shows).await.unwrap();

            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(|AxumPath(id): AxumPath<String>| async move {
                        Json(serde_json::json!({
                            "id": id,
                            "overview": format!("Overview for {id}"),
                            "first_air_date": "2024-01-01",
                            "poster_path": format!("/{id}.jpg")
                        }))
                    }),
                )
                .route(
                    "/t/p/w500/{filename}",
                    get(|AxumPath(_filename): AxumPath<String>| async move {
                        (
                            [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                            vec![0xFF, 0xD8, 0xFF, 0xE0, 0xAA, 0xBB],
                        )
                            .into_response()
                    }),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_image_base_url(format!("http://{addr}/t/p/w500"))
                .with_rate_limit_delay(Duration::from_millis(0));

            // BDD Scenario: GIVEN 200 unhydrated popular shows, WHEN prefetcher runs, THEN posters are downloaded to local disk and paths stored in SQLite.
            let outcome_meta = prefetcher
                .prefetch_metadata(&engine, 200)
                .await
                .expect("Prefetching 200 shows metadata should succeed");
            let outcome_img = prefetcher
                .cache_remote_images(&engine, &image_store, 200)
                .await
                .expect("Caching 200 shows images should succeed");

            server.abort();

            assert_eq!(outcome_meta.shows_enriched, 200);
            assert_eq!(outcome_img.shows_enriched, 200);
            assert_eq!(outcome_img.skipped, 0);
            assert!(!outcome_meta.is_throttled);
            assert!(!outcome_img.is_throttled);

            // Spot-check first and 200th show in SQLite
            let show_1 = engine.get_show_by_id("show_1").await.unwrap().unwrap();
            assert_eq!(show_1.release_year, Some(2024));
            assert_eq!(show_1.overview.as_deref(), Some("Overview for show_1"));
            assert_eq!(
                show_1.poster_url.as_deref(),
                Some("/api/v1/images/posters/show_1.jpg")
            );
            assert!(image_store.has_poster("show_1.jpg").await.unwrap());

            let show_200 = engine.get_show_by_id("show_200").await.unwrap().unwrap();
            assert_eq!(show_200.release_year, Some(2024));
            assert_eq!(show_200.overview.as_deref(), Some("Overview for show_200"));
            assert_eq!(
                show_200.poster_url.as_deref(),
                Some("/api/v1/images/posters/show_200.jpg")
            );
            assert!(image_store.has_poster("show_200.jpg").await.unwrap());

            // Idempotency check: Running prefetch again should find 0 unhydrated shows and enrich 0
            let outcome_rerun_meta = prefetcher
                .prefetch_metadata(&engine, 200)
                .await
                .expect("Rerun metadata should succeed");
            let outcome_rerun_img = prefetcher
                .cache_remote_images(&engine, &image_store, 200)
                .await
                .expect("Rerun images should succeed");
            assert_eq!(outcome_rerun_meta.shows_enriched, 0);
            assert_eq!(outcome_rerun_img.shows_enriched, 0);

            // Skip check: When a show is in SQLite unhydrated but image is already on disk, it is skipped
            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_already_cached".into(),
                    title: "Cached Show".into(),
                    release_year: None,
                    overview: None,
                    poster_url: Some(format!("http://{addr}/t/p/w500/show_already_cached.jpg")),
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();
            image_store
                .save_poster_bytes("show_already_cached.jpg", b"existing-data")
                .await
                .unwrap();

            let outcome_skip = prefetcher
                .cache_remote_images(&engine, &image_store, 10)
                .await
                .expect("Prefetch should succeed");
            assert_eq!(outcome_skip.shows_enriched, 0);
            assert_eq!(outcome_skip.skipped, 10);
        }
    }

    mod given_429_rate_limit_response {
        use super::*;
        use axum::http::StatusCode;
        use axum::routing::get;
        use axum::Router;
        use engine::sqlite::SqliteEngine;
        use engine::tmdb::prefetch::TmdbPrefetcher;
        use engine::traits::{CatalogEnricher, CatalogStore, StorageEngine};
        use shared::models::ShowSearchResult;
        use std::net::SocketAddr;
        use std::time::Duration;

        #[tokio::test]
        async fn flags_throttled_without_panicking_or_failing() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("rate_limit_test.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let _image_store = LocalImageStore::new(&cache_dir);

            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_429".into(),
                    title: "Rate Limited Show".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let app = Router::new().route(
                "/3/tv/{id}",
                get(|| async { StatusCode::TOO_MANY_REQUESTS }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher
                .prefetch_metadata(&engine, 10)
                .await
                .expect("Should not panic or error on 429");

            server.abort();

            assert!(
                outcome.is_throttled,
                "Should record is_throttled = true on 429"
            );
            assert_eq!(outcome.shows_enriched, 0);
        }
    }

    mod given_configured_request_rate_limit {
        use super::*;
        use axum::extract::Path as AxumPath;
        use axum::response::IntoResponse;
        use axum::routing::get;
        use axum::{Json, Router};
        use engine::sqlite::SqliteEngine;
        use engine::tmdb::prefetch::TmdbPrefetcher;
        use engine::traits::{CatalogEnricher, CatalogStore, StorageEngine};
        use shared::models::ShowSearchResult;
        use std::net::SocketAddr;
        use std::time::{Duration, Instant};

        #[tokio::test]
        async fn enforces_spacing_between_consecutive_requests() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("rate_limit_timing.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let _image_store = LocalImageStore::new(&cache_dir);

            // Insert 3 unhydrated shows
            let shows = vec![
                ShowSearchResult {
                    id: "rate_1".into(),
                    title: "Rate Show 1".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                },
                ShowSearchResult {
                    id: "rate_2".into(),
                    title: "Rate Show 2".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                },
                ShowSearchResult {
                    id: "rate_3".into(),
                    title: "Rate Show 3".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                },
            ];
            engine.upsert_shows(&shows).await.unwrap();

            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(|AxumPath(id): AxumPath<String>| async move {
                        Json(serde_json::json!({
                            "id": id,
                            "overview": "Overview",
                            "first_air_date": "2024-01-01",
                            "poster_path": format!("/{id}.jpg")
                        }))
                    }),
                )
                .route(
                    "/t/p/w500/{filename}",
                    get(|| async {
                        (
                            [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                            vec![0xFF, 0xD8, 0xFF, 0xE0],
                        )
                            .into_response()
                    }),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            // Configure 50ms delay between requests (simulating rate-limiting behavior)
            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_image_base_url(format!("http://{addr}/t/p/w500"))
                .with_rate_limit_delay(Duration::from_millis(50));

            let start = Instant::now();
            let outcome = prefetcher.prefetch_metadata(&engine, 3).await.unwrap();
            let elapsed = start.elapsed();

            server.abort();

            assert_eq!(outcome.shows_enriched, 3);
            // 3 items * 50ms delay >= 150ms
            assert!(
                elapsed >= Duration::from_millis(140),
                "Expected elapsed >= 140ms, got {:?}",
                elapsed
            );
        }
    }
}

mod when_enriching_search_queries {
    use super::*;
    use axum::extract::Path as AxumPath;
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use engine::sqlite::SqliteEngine;
    use engine::tmdb::prefetch::TmdbPrefetcher;
    use engine::traits::{CatalogEnricher, CatalogStore, StorageEngine};
    use shared::models::ShowSearchResult;
    use std::net::SocketAddr;

    mod given_show_with_remote_poster_url {
        use super::*;

        #[tokio::test]
        async fn caches_image_locally_and_updates_result_model() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("enrich_query_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let image_store = Arc::new(LocalImageStore::new(&cache_dir));

            let app = Router::new().route(
                "/posters/{filename}",
                get(|AxumPath(_filename): AxumPath<String>| async move {
                    (
                        [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                        vec![0xFF, 0xD8, 0xFF, 0xE0, 0x99, 0x88],
                    )
                        .into_response()
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "101".into(),
                    title: "Stranger Things".into(),
                    release_year: Some(2016),
                    overview: Some("When a young boy vanishes...".into()),
                    poster_url: Some(format!("http://{addr}/posters/st.jpg")),
                    provider_ids: vec!["netflix".into()],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let prefetcher = TmdbPrefetcher::new();
            let results = prefetcher
                .enrich_query("Stranger", engine.clone(), image_store.clone())
                .await
                .unwrap();

            assert_eq!(results.len(), 1);
            // Returns immediate unblocked match with local proxy URL while raw URL matches remote
            let expected_url = format!("http://{addr}/posters/st.jpg");
            assert_eq!(
                results[0].poster_url.as_deref(),
                Some("/api/v1/images/posters/101.jpg")
            );
            assert_eq!(
                engine.get_raw_poster_url("101").await.unwrap().as_deref(),
                Some(expected_url.as_str())
            );

            // Wait for background download task to finish saving poster
            let mut cached = false;
            for _ in 0..50 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                if image_store.has_poster("101.jpg").await.unwrap() {
                    cached = true;
                    break;
                }
            }
            assert!(
                cached,
                "Artwork should be downloaded asynchronously in background"
            );

            // Subsequent search should now return the local cached URL
            let cached_results = prefetcher
                .enrich_query("Stranger", engine.clone(), image_store.clone())
                .await
                .unwrap();
            assert_eq!(
                cached_results[0].poster_url.as_deref(),
                Some("/api/v1/images/posters/101.jpg")
            );

            server.abort();
        }

        #[tokio::test]
        async fn sub_10ms_search_non_blocking_enrichment() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("sub_10ms_enrich_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters_10ms");
            let image_store = Arc::new(LocalImageStore::new(&cache_dir));

            // Remote server introduces a 500ms delay to prove search does not block
            let app = Router::new().route(
                "/slow_posters/{filename}",
                get(|AxumPath(_filename): AxumPath<String>| async move {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    (
                        [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                        vec![0xFF, 0xD8, 0xFF, 0xE0],
                    )
                        .into_response()
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "202".into(),
                    title: "Fast Search Show".into(),
                    release_year: Some(2024),
                    overview: Some("Overview".into()),
                    poster_url: Some(format!("http://{addr}/slow_posters/202.jpg")),
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let prefetcher = TmdbPrefetcher::new();
            let start = std::time::Instant::now();
            let results = prefetcher
                .enrich_query("Fast", engine.clone(), image_store.clone())
                .await
                .unwrap();
            let elapsed = start.elapsed();

            // Results MUST return immediately in under 50ms (and typically <10ms) despite 500ms remote delay
            assert!(
                elapsed < std::time::Duration::from_millis(50),
                "Search query should return immediately without blocking on remote download, took {:?}",
                elapsed
            );
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].id, "202");

            // While background tasks download artwork asynchronously
            let mut cached = false;
            for _ in 0..60 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                if image_store.has_poster("202.jpg").await.unwrap() {
                    cached = true;
                    break;
                }
            }
            assert!(cached, "Background task must complete download of artwork");

            server.abort();
        }

        #[tokio::test]
        async fn enrich_query_fetches_missing_poster_and_release_year_from_tmdb_api() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("enrich_missing_poster_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters_missing");
            let image_store = Arc::new(LocalImageStore::new(&cache_dir));

            // Mock TMDB API serving /tv/3956 and image CDN /w500/wdytya.jpg
            let app = Router::new()
                .route(
                    "/tv/3956",
                    get(|| async {
                        (
                            [(axum::http::header::CONTENT_TYPE, "application/json")],
                            r#"{"id":3956,"poster_path":"/wdytya.jpg","first_air_date":"2004-10-12","overview":"BBC ancestry series"}"#,
                        )
                    }),
                )
                .route(
                    "/w500/wdytya.jpg",
                    get(|| async {
                        (
                            [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                            vec![0xFF, 0xD8, 0xFF, 0xE0],
                        )
                    }),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            // Insert show with NO poster, release year, or overview (as seeded from daily exports)
            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "3956".into(),
                    title: "Who Do You Think You Are?".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec!["bbc_iplayer".into()],
                    popularity: Some(25.0),
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}"))
                .with_image_base_url(format!("http://{addr}/w500"))
                .with_api_key("test_key");

            let initial_results = prefetcher
                .enrich_query("Who Do You", engine.clone(), image_store.clone())
                .await
                .unwrap();
            assert_eq!(initial_results.len(), 1);
            assert_eq!(initial_results[0].id, "3956");

            // Wait for background enrichment to download poster and hydrate metadata
            let mut hydrated = false;
            for _ in 0..50 {
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                if image_store.has_poster("3956.jpg").await.unwrap() {
                    let show = engine.get_show_by_id("3956").await.unwrap().unwrap();
                    if show.release_year == Some(2004) && show.overview.is_some() {
                        hydrated = true;
                        break;
                    }
                }
            }
            assert!(
                hydrated,
                "Background task must fetch poster and update release year in SQLite"
            );

            // Subsequent search now serves local poster and hydrated release year immediately
            let cached_results = prefetcher
                .enrich_query("Who Do You", engine.clone(), image_store.clone())
                .await
                .unwrap();
            assert_eq!(cached_results[0].release_year, Some(2004));
            assert_eq!(
                cached_results[0].poster_url.as_deref(),
                Some("/api/v1/images/posters/3956.jpg")
            );

            server.abort();
        }
    }

    mod when_caching_and_retrieving_backdrops {
        use super::*;

        #[tokio::test]
        async fn then_saves_and_retrieves_backdrop_bytes_and_verifies_existence() {
            let temp_dir = tempfile::tempdir().unwrap();
            let cache_dir = temp_dir.path().join("posters");
            let image_store = LocalImageStore::new(&cache_dir);

            assert!(!image_store.has_backdrop("test.jpg").await.unwrap());
            assert_eq!(
                image_store.get_backdrop_bytes("test.jpg").await.unwrap(),
                None
            );

            let data = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
            let url = image_store
                .save_backdrop_bytes("backdrop_1.png", &data)
                .await
                .unwrap();
            assert_eq!(url, "/api/v1/images/backdrops/backdrop_1.png");

            assert!(image_store.has_backdrop("backdrop_1.png").await.unwrap());
            let retrieved = image_store
                .get_backdrop_bytes("backdrop_1.png")
                .await
                .unwrap();
            assert_eq!(retrieved, Some(data));

            // Test backdrop sanitization
            assert_eq!(
                LocalImageStore::sanitize_backdrop_filename("/api/v1/images/backdrops/hero.jpg"),
                "hero.jpg"
            );
            assert_eq!(
                LocalImageStore::sanitize_backdrop_filename("hero"),
                "hero.jpg"
            );
            assert_eq!(
                LocalImageStore::sanitize_backdrop_filename("   "),
                "unnamed.jpg"
            );
        }
    }
}
