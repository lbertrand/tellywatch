use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use engine::sqlite::SqliteEngine;
use engine::tmdb::prefetch::TmdbPrefetcher;
use engine::traits::{CatalogEnricher, CatalogStore, StorageEngine};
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

            // THEN the worker updates overview = 'none' and never queries TMDB for that show again
            let pool = engine.pool().await.unwrap();
            let (overview,): (Option<String>,) =
                sqlx::query_as("SELECT overview FROM shows WHERE id = 'show_404'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();

            assert_eq!(
                overview.as_deref(),
                Some("none"),
                "overview must be 'none' (Unavailable) on 404"
            );

            let missing_after = engine.get_shows_missing_metadata(10).await.unwrap();
            assert!(
                missing_after.is_empty(),
                "Show with overview = 'none' must not be returned by get_shows_missing_metadata"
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

            // THEN the worker leaves overview = None and applies cooldown throttling
            assert!(
                outcome.is_throttled,
                "is_throttled must be true when TMDB returns 500"
            );
            assert_eq!(outcome.shows_enriched, 0);

            let pool = engine.pool().await.unwrap();
            let (overview,): (Option<String>,) =
                sqlx::query_as("SELECT overview FROM shows WHERE id = 'show_500'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();

            assert_eq!(
                overview, None,
                "overview must remain None (Pending) on 500 server error"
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

            // THEN the 404 show is marked with overview = 'none'
            let pool = engine.pool().await.unwrap();
            let (overview_42,): (Option<String>,) =
                sqlx::query_as("SELECT overview FROM shows WHERE id = 'show_42'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(
                overview_42.as_deref(),
                Some("none"),
                "show_42 must have overview = 'none'"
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
