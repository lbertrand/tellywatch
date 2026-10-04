use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use engine::cache::LocalImageStore;
use engine::sqlite::SqliteEngine;
use engine::tmdb::prefetch::TmdbPrefetcher;
use engine::traits::{CatalogEnricher, CatalogStore, PosterStatus, ShowSyncStatus, StorageEngine};
use shared::models::ShowSearchResult;
use std::net::SocketAddr;
use std::time::Duration;

mod when_prefetching_metadata {
    use super::*;

    mod given_404_not_found {
        use super::*;

        #[tokio::test]
        async fn test_metadata_prefetch_404_marks_metadata_status_unavailable() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_404_meta.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            // GIVEN a show in `shows` with metadata_status = 0
            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_404".into(),
                    title: "Missing Show".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: Some(10.0),
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let missing_before = engine.get_shows_missing_metadata(10).await.unwrap();
            assert_eq!(missing_before.len(), 1);
            assert_eq!(missing_before[0].id, "show_404");

            // WHEN TMDB returns HTTP 404 Not Found during metadata prefetching
            let app = Router::new().route("/3/tv/{id}", get(|| async { StatusCode::NOT_FOUND }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::ZERO);

            let outcome = prefetcher.prefetch_metadata(&engine, 10).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_enriched, 0);
            assert_eq!(outcome.skipped, 1);
            assert!(!outcome.is_throttled);

            // THEN the worker updates metadata_status = 2 and never queries TMDB for that show again
            let pool = engine.pool().await.unwrap();
            let (status,): (i64,) =
                sqlx::query_as("SELECT metadata_status FROM shows WHERE id = 'show_404'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();

            assert_eq!(
                status,
                ShowSyncStatus::Unavailable.as_db_value(),
                "metadata_status must be marked 2 (Unavailable) on 404"
            );

            let missing_after = engine.get_shows_missing_metadata(10).await.unwrap();
            assert!(
                missing_after.is_empty(),
                "Show with metadata_status = 2 must not be returned by get_shows_missing_metadata"
            );
        }
    }

    mod given_500_internal_server_error {
        use super::*;

        #[tokio::test]
        async fn test_metadata_prefetch_500_leaves_status_pending_and_applies_throttling() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_500_meta.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            // GIVEN a show with metadata_status = 0
            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_500".into(),
                    title: "Error 500 Show".into(),
                    release_year: None,
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: Some(30.0),
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            // WHEN TMDB returns HTTP 500 Internal Server Error
            let app = Router::new().route(
                "/3/tv/{id}",
                get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::ZERO);

            let outcome = prefetcher.prefetch_metadata(&engine, 10).await.unwrap();
            server.abort();

            // THEN the worker leaves metadata_status = 0 and applies cooldown throttling
            assert!(
                outcome.is_throttled,
                "is_throttled must be true when TMDB returns 500"
            );
            assert_eq!(outcome.shows_enriched, 0);

            let pool = engine.pool().await.unwrap();
            let (status,): (i64,) =
                sqlx::query_as("SELECT metadata_status FROM shows WHERE id = 'show_500'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();

            assert_eq!(
                status,
                ShowSyncStatus::Pending.as_db_value(),
                "metadata_status must remain 0 (Pending) on 500 server error"
            );
        }
    }
}

mod when_caching_remote_images {
    use super::*;

    mod given_404_not_found {
        use super::*;

        #[tokio::test]
        async fn test_image_prefetch_404_marks_poster_status_unavailable_and_preserves_url() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_404_img.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let image_store = LocalImageStore::new(&cache_dir);

            // Mock CDN serving 404 Not Found
            let app = Router::new().route(
                "/t/p/w500/{filename}",
                get(|| async { StatusCode::NOT_FOUND }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let remote_url = format!("http://{addr}/t/p/w500/missing.jpg");

            // GIVEN a show with poster_status = 0 and remote URL
            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_img_404".into(),
                    title: "Show Missing Poster".into(),
                    release_year: Some(2022),
                    overview: Some("Overview".into()),
                    poster_url: Some(remote_url.clone()),
                    provider_ids: vec![],
                    popularity: Some(20.0),
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let needs_cache_before = engine.get_shows_needing_image_cache(10).await.unwrap();
            assert_eq!(needs_cache_before.len(), 1);

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::ZERO);

            // WHEN the image CDN returns HTTP 404 Not Found
            let outcome = prefetcher
                .cache_remote_images(&engine, &image_store, 10)
                .await
                .unwrap();
            server.abort();

            assert_eq!(outcome.shows_enriched, 0);
            assert_eq!(outcome.skipped, 1);
            assert!(!outcome.is_throttled);

            // THEN the worker updates poster_status = 2 and leaves shows.poster_url intact without crashing
            let pool = engine.pool().await.unwrap();
            let (db_poster_status, db_poster_url): (i64, Option<String>) = sqlx::query_as(
                "SELECT poster_status, poster_url FROM shows WHERE id = 'show_img_404'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(
                db_poster_status,
                PosterStatus::Unavailable.as_db_value(),
                "poster_status must be marked 2 (Unavailable) on 404"
            );
            assert_eq!(
                db_poster_url.as_deref(),
                Some(remote_url.as_str()),
                "shows.poster_url must remain intact in SQLite"
            );

            // And it is never returned by get_shows_needing_image_cache again
            let needs_cache_after = engine.get_shows_needing_image_cache(10).await.unwrap();
            assert!(
                needs_cache_after.is_empty(),
                "Show with poster_status = 2 must not be returned by get_shows_needing_image_cache"
            );
        }
    }

    mod given_500_or_timeout {
        use super::*;

        #[tokio::test]
        async fn test_image_prefetch_500_or_timeout_leaves_status_remote_and_applies_throttling() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_500_img.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let image_store = LocalImageStore::new(&cache_dir);

            // Mock CDN returning 500 Internal Server Error
            let app = Router::new().route(
                "/t/p/w500/{filename}",
                get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let remote_url = format!("http://{addr}/t/p/w500/broken.jpg");

            // GIVEN a show with poster_status = 0 and remote URL
            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_img_500".into(),
                    title: "Show Error 500 Poster".into(),
                    release_year: Some(2023),
                    overview: Some("Overview".into()),
                    poster_url: Some(remote_url.clone()),
                    provider_ids: vec![],
                    popularity: Some(40.0),
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::ZERO);

            // WHEN the image CDN returns HTTP 500
            let outcome = prefetcher
                .cache_remote_images(&engine, &image_store, 10)
                .await
                .unwrap();
            server.abort();

            // THEN the worker leaves poster_status = 0 and applies cooldown throttling
            assert!(
                outcome.is_throttled,
                "is_throttled must be true when image CDN returns 500"
            );
            assert_eq!(outcome.shows_enriched, 0);

            let pool = engine.pool().await.unwrap();
            let (db_poster_status, db_poster_url): (i64, Option<String>) = sqlx::query_as(
                "SELECT poster_status, poster_url FROM shows WHERE id = 'show_img_500'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(
                db_poster_status,
                PosterStatus::Remote.as_db_value(),
                "poster_status must remain 0 (Remote) on 500 error"
            );
            assert_eq!(
                db_poster_url.as_deref(),
                Some(remote_url.as_str()),
                "shows.poster_url must remain unchanged"
            );
        }
    }
}

mod when_receiving_terminal_4xx_client_errors {
    use super::*;

    mod given_client_error {
        use super::*;

        #[tokio::test]
        async fn test_terminal_4xx_client_errors_mark_unavailable() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_4xx_terminal.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let cache_dir = temp_dir.path().join("posters");
            let image_store = LocalImageStore::new(&cache_dir);

            // Mock API and CDN returning 422 Unprocessable Entity (a 4xx client error)
            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(|| async { StatusCode::UNPROCESSABLE_ENTITY }),
                )
                .route(
                    "/t/p/w500/{filename}",
                    get(|| async { StatusCode::GONE }), // 410 Gone
                );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let remote_url = format!("http://{addr}/t/p/w500/gone.jpg");

            engine
                .upsert_shows(&[ShowSearchResult {
                    id: "show_4xx".into(),
                    title: "Client Error Show".into(),
                    release_year: None,
                    overview: None,
                    poster_url: Some(remote_url.clone()),
                    provider_ids: vec![],
                    popularity: Some(50.0),
                    imdb_id: None,
                    tvdb_id: None,
                }])
                .await
                .unwrap();

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::ZERO);

            // Prefetch metadata receives 422 -> marks metadata_status = 2 (Unavailable)
            let meta_outcome = prefetcher.prefetch_metadata(&engine, 10).await.unwrap();
            assert_eq!(meta_outcome.skipped, 1);
            assert!(!meta_outcome.is_throttled);

            // Cache remote images receives 410 -> marks poster_status = 2 (Unavailable)
            let img_outcome = prefetcher
                .cache_remote_images(&engine, &image_store, 10)
                .await
                .unwrap();
            assert_eq!(img_outcome.skipped, 1);
            assert!(!img_outcome.is_throttled);

            server.abort();

            let pool = engine.pool().await.unwrap();
            let (db_meta_status, db_poster_status, db_poster_url): (i64, i64, Option<String>) =
                sqlx::query_as(
                    "SELECT metadata_status, poster_status, poster_url FROM shows WHERE id = 'show_4xx'",
                )
                .fetch_one(&pool)
                .await
                .unwrap();

            assert_eq!(
                db_meta_status,
                ShowSyncStatus::Unavailable.as_db_value(),
                "metadata_status must be 2 (Unavailable) on 4xx"
            );
            assert_eq!(
                db_poster_status,
                PosterStatus::Unavailable.as_db_value(),
                "poster_status must be 2 (Unavailable) on 4xx"
            );
            assert_eq!(
                db_poster_url.as_deref(),
                Some(remote_url.as_str()),
                "poster_url must be preserved"
            );
        }
    }
}

mod when_batch_prefetching {
    use super::*;

    mod given_200_shows_where_one_404s_and_199_succeed {
        use super::*;
        use axum::response::IntoResponse;

        #[tokio::test]
        async fn test_batch_prefetch_with_200_shows_advances_past_404_without_looping() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_200_shows_batch.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            // GIVEN 200 shows in the database
            let mut shows = Vec::with_capacity(200);
            for i in 1..=200 {
                shows.push(ShowSearchResult {
                    id: format!("show_{i}"),
                    title: format!("Show {i}"),
                    release_year: Some(2020),
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: Some(100.0 - (i as f64) * 0.1),
                    imdb_id: None,
                    tvdb_id: None,
                });
            }
            engine.upsert_shows(&shows).await.unwrap();

            let missing_initial = engine.get_shows_missing_metadata(200).await.unwrap();
            assert_eq!(missing_initial.len(), 200);

            // Mock server: show_42 returns 404, all others return valid metadata
            let app = Router::new().route(
                "/3/tv/{id}",
                get(
                    |axum::extract::Path(id): axum::extract::Path<String>| async move {
                        if id == "show_42" {
                            StatusCode::NOT_FOUND.into_response()
                        } else {
                            let json = serde_json::json!({
                                "id": id,
                                "overview": format!("Overview for {id}"),
                                "first_air_date": "2020-01-01",
                                "poster_path": format!("/{id}.jpg"),
                            });
                            (StatusCode::OK, axum::Json(json)).into_response()
                        }
                    },
                ),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = TmdbPrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_concurrency(8)
                .with_rate_limit_delay(Duration::ZERO);

            // WHEN prefetcher executes batch processing
            let outcome = prefetcher.prefetch_metadata(&engine, 200).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_enriched, 199);
            assert_eq!(outcome.skipped, 1);
            assert!(!outcome.is_throttled);

            // THEN the 404 show is marked with status 2
            let pool = engine.pool().await.unwrap();
            let (status_42,): (i64,) =
                sqlx::query_as("SELECT metadata_status FROM shows WHERE id = 'show_42'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(
                status_42,
                ShowSyncStatus::Unavailable.as_db_value(),
                "show_42 must have metadata_status = 2"
            );

            // And subsequent batch queries advance without looping on the same show
            let missing_after = engine.get_shows_missing_metadata(200).await.unwrap();
            assert!(
                missing_after.is_empty(),
                "All shows must be drained from missing metadata queue without looping on show_42"
            );
        }
    }
}
