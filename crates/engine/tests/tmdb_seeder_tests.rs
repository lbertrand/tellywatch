use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use engine::pure::daily_export::format_date_tmdb;
use engine::sqlite::SqliteEngine;
use engine::tmdb::seeder::TmdbExportSeeder;
use engine::traits::{CatalogStore, StorageEngine, TmdbSeeder};
use engine::MockTmdbSeeder;
use shared::models::{CatalogSyncMetadata, EngineError, SyncOutcome};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Write;

fn compress_to_gzip(input: &str) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(input.as_bytes())
        .expect("Failed to compress test input");
    encoder.finish().expect("Failed to finish gzip compression")
}

async fn spawn_test_server(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("Failed to bind ephemeral test server port");
    let addr = listener.local_addr().expect("Failed to get local address");
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("Test server failed");
    });
    format!("http://{}", addr)
}

mod when_syncing_catalog {
    use super::*;

    mod given_empty_catalog {
        use super::*;

        #[tokio::test]
        async fn fetches_and_decompresses_today_snapshot_atomically() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_today.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let fixed_ts = 1789560000; // 2026-09-16 12:00:00 UTC
            let today_date = format_date_tmdb(fixed_ts);
            let expected_route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");

            let sample_dump = "{\"id\":1001,\"name\":\"Slow Horses\",\"release_year\":2022,\"overview\":\"Slough House MI5\",\"poster_path\":\"/slow.jpg\"}\n{\"id\":1002,\"name\":\"Sherlock\",\"first_air_date\":\"2010-07-25\",\"overview\":\"Baker Street\",\"poster_url\":\"https://example.com/sherlock.jpg\"}\n";
            let compressed_bytes = compress_to_gzip(sample_dump);

            let app = Router::new().route(
                &expected_route,
                get({
                    let body = compressed_bytes.clone();
                    move || {
                        let b = body.clone();
                        async move {
                            (
                                StatusCode::OK,
                                [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                                b,
                            )
                                .into_response()
                        }
                    }
                }),
            );

            let base_url = spawn_test_server(app).await;
            let seeder = TmdbExportSeeder::new()
                .with_base_url(base_url)
                .with_clock(move || fixed_ts);

            let outcome = seeder
                .sync_catalog(&engine, false)
                .await
                .expect("Sync failed");
            assert_eq!(outcome, SyncOutcome::Success);

            // Verify shows were upserted into SQLite FTS index
            let search_horses = engine.search_shows("Horses").await.unwrap();
            assert_eq!(search_horses.len(), 1);
            assert_eq!(search_horses[0].id, "1001");
            assert_eq!(search_horses[0].title, "Slow Horses");
            assert_eq!(search_horses[0].release_year, Some(2022));

            let search_sherlock = engine.search_shows("Sherlock").await.unwrap();
            assert_eq!(search_sherlock.len(), 1);
            assert_eq!(search_sherlock[0].id, "1002");
            assert_eq!(search_sherlock[0].release_year, Some(2010));

            // Verify catalog stats
            let stats = engine.get_catalog_stats().await.unwrap();
            assert_eq!(stats.total_shows, 2);

            // Verify sync metadata
            let meta = engine.get_sync_metadata().await.unwrap().unwrap();
            assert_eq!(meta.outcome, SyncOutcome::Success);
            assert_eq!(meta.total_synced, 2);
            assert!(meta.last_synced_at.contains("2026-09-16"));
        }

        #[tokio::test]
        async fn when_sync_catalog_completes_then_inserted_shows_are_initialized_with_status_zero()
        {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_status_zero.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let fixed_ts = 1789560000;
            let today_date = format_date_tmdb(fixed_ts);
            let expected_route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");

            let sample_dump = "{\"id\":9901,\"name\":\"Status Zero Show\",\"popularity\":15.5}\n";
            let compressed_bytes = compress_to_gzip(sample_dump);

            let app = Router::new().route(
                &expected_route,
                get({
                    let body = compressed_bytes.clone();
                    move || {
                        let b = body.clone();
                        async move {
                            (
                                StatusCode::OK,
                                [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                                b,
                            )
                                .into_response()
                        }
                    }
                }),
            );

            let base_url = spawn_test_server(app).await;
            let seeder = TmdbExportSeeder::new()
                .with_base_url(base_url)
                .with_clock(move || fixed_ts);

            let outcome = seeder
                .sync_catalog(&engine, false)
                .await
                .expect("Sync failed");
            assert_eq!(outcome, SyncOutcome::Success);

            let pool = engine.pool().await.unwrap();
            let job_count: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM tmdb_jobs WHERE show_id = '9901' AND status = 0",
            )
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(
                job_count.0, 1,
                "tmdb_jobs must have pending job for show 9901"
            );
        }
    }

    mod given_missing_today_snapshot {
        use super::*;

        #[tokio::test]
        async fn falls_back_to_yesterday_snapshot() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_fallback.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let fixed_ts = 1789560000; // 2026-09-16 12:00:00 UTC
            let today_date = format_date_tmdb(fixed_ts);
            let yesterday_date = format_date_tmdb(fixed_ts - 86400);

            let today_route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");
            let yesterday_route = format!("/p/exports/tv_series_ids_{yesterday_date}.json.gz");

            let sample_dump = "{\"id\":2001,\"name\":\"Doctor Who\",\"release_year\":2005,\"overview\":\"Time Lord adventures\"}\n";
            let compressed_dump = compress_to_gzip(sample_dump);

            let app = Router::new()
                .route(
                    &today_route,
                    get(|| async { (StatusCode::NOT_FOUND, "Not generated yet").into_response() }),
                )
                .route(
                    &yesterday_route,
                    get({
                        let body = compressed_dump.clone();
                        move || {
                            let b = body.clone();
                            async move {
                                (
                                    StatusCode::OK,
                                    [(
                                        axum::http::header::CONTENT_TYPE,
                                        "application/octet-stream",
                                    )],
                                    b,
                                )
                                    .into_response()
                            }
                        }
                    }),
                );

            let base_url = spawn_test_server(app).await;
            let seeder = TmdbExportSeeder::new()
                .with_base_url(base_url)
                .with_clock(move || fixed_ts);

            let outcome = seeder.sync_catalog(&engine, false).await.unwrap();
            assert_eq!(outcome, SyncOutcome::Success);

            let shows = engine.search_shows("Doctor").await.unwrap();
            assert_eq!(shows.len(), 1);
            assert_eq!(shows[0].title, "Doctor Who");

            let meta = engine.get_sync_metadata().await.unwrap().unwrap();
            assert_eq!(meta.outcome, SyncOutcome::Success);
            assert_eq!(meta.total_synced, 1);
        }

        #[tokio::test]
        async fn falls_back_to_yesterday_when_today_returns_403_forbidden() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_fallback_403.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let fixed_ts = 1789560000; // 2026-09-16 12:00:00 UTC
            let today_date = format_date_tmdb(fixed_ts);
            let yesterday_date = format_date_tmdb(fixed_ts - 86400);

            let today_route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");
            let yesterday_route = format!("/p/exports/tv_series_ids_{yesterday_date}.json.gz");

            let sample_dump = "{\"id\":3001,\"name\":\"Severance\",\"release_year\":2022,\"overview\":\"Lumon mysteries\"}\n";
            let compressed_dump = compress_to_gzip(sample_dump);

            let app = Router::new()
                .route(
                    &today_route,
                    get(|| async { (StatusCode::FORBIDDEN, "AccessDenied").into_response() }),
                )
                .route(
                    &yesterday_route,
                    get({
                        let body = compressed_dump.clone();
                        move || {
                            let b = body.clone();
                            async move {
                                (
                                    StatusCode::OK,
                                    [(
                                        axum::http::header::CONTENT_TYPE,
                                        "application/octet-stream",
                                    )],
                                    b,
                                )
                                    .into_response()
                            }
                        }
                    }),
                );

            let base_url = spawn_test_server(app).await;
            let seeder = TmdbExportSeeder::new()
                .with_base_url(base_url)
                .with_clock(move || fixed_ts);

            let outcome = seeder.sync_catalog(&engine, false).await.unwrap();
            assert_eq!(outcome, SyncOutcome::Success);

            let shows = engine.search_shows("Severance").await.unwrap();
            assert_eq!(shows.len(), 1);
            assert_eq!(shows[0].title, "Severance");
        }
    }

    mod given_cooldown_period {
        use super::*;

        #[tokio::test]
        async fn skips_sync_when_synced_within_24_hours_unforced() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_cooldown.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            // Seed 1 show and metadata synced 2 hours ago (7200 seconds ago)
            let fixed_now = 1789560000;
            let two_hours_ago = fixed_now - 7200;
            let show = shared::models::ShowSearchResult {
                id: "existing_1".into(),
                title: "Existing Show".into(),
                release_year: Some(2020),
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            };
            engine.upsert_shows(&[show]).await.unwrap();

            let meta = CatalogSyncMetadata {
                last_synced_at: engine::pure::daily_export::format_rfc3339(two_hours_ago),
                outcome: SyncOutcome::Success,
                total_synced: 1,
            };
            engine.set_sync_metadata(&meta).await.unwrap();

            let request_count = Arc::new(AtomicUsize::new(0));
            let counter = request_count.clone();

            let app = Router::new().fallback({
                move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                    async { (StatusCode::OK, "{}").into_response() }
                }
            });

            let base_url = spawn_test_server(app).await;
            let seeder = TmdbExportSeeder::new()
                .with_base_url(base_url)
                .with_clock(move || fixed_now);

            // Unforced sync: should skip downloading because <24h ago
            let outcome = seeder.sync_catalog(&engine, false).await.unwrap();
            assert_eq!(outcome, SyncOutcome::Success);
            assert_eq!(
                request_count.load(Ordering::SeqCst),
                0,
                "Should not have made any network requests during cooldown"
            );
        }

        #[tokio::test]
        async fn bypasses_cooldown_when_forced() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_force.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let fixed_now = 1789560000;
            let two_hours_ago = fixed_now - 7200;

            let show = shared::models::ShowSearchResult {
                id: "existing_2".into(),
                title: "Existing".into(),
                release_year: Some(2021),
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            };
            engine.upsert_shows(&[show]).await.unwrap();

            let meta = CatalogSyncMetadata {
                last_synced_at: engine::pure::daily_export::format_rfc3339(two_hours_ago),
                outcome: SyncOutcome::Success,
                total_synced: 1,
            };
            engine.set_sync_metadata(&meta).await.unwrap();

            let today_date = format_date_tmdb(fixed_now);
            let today_route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");
            let dump = "{\"id\":3001,\"name\":\"Forced Ingest Show\",\"release_year\":2024}\n";
            let compressed_forced_dump = compress_to_gzip(dump);

            let app = Router::new().route(
                &today_route,
                get({
                    let d = compressed_forced_dump.clone();
                    move || {
                        let body = d.clone();
                        async move {
                            (
                                StatusCode::OK,
                                [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                                body,
                            )
                                .into_response()
                        }
                    }
                }),
            );

            let base_url = spawn_test_server(app).await;
            let seeder = TmdbExportSeeder::new()
                .with_base_url(base_url)
                .with_clock(move || fixed_now);

            // Forced sync: should bypass cooldown and fetch
            let outcome = seeder.sync_catalog(&engine, true).await.unwrap();
            assert_eq!(outcome, SyncOutcome::Success);

            let shows = engine.search_shows("Forced").await.unwrap();
            assert_eq!(shows.len(), 1);
            assert_eq!(shows[0].id, "3001");
        }
    }

    mod given_network_or_upstream_failure {
        use super::*;

        #[tokio::test]
        async fn offline_network_failure_records_failed_outcome_without_crashing() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_offline.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            // Use an unroutable / closed local port to simulate network disconnection
            let seeder = TmdbExportSeeder::new()
                .with_base_url("http://127.0.0.1:1")
                .with_timeout(Duration::from_millis(200));

            let outcome = seeder.sync_catalog(&engine, false).await.unwrap();
            match outcome {
                SyncOutcome::Failed(msg) => {
                    assert!(
                        msg.contains("Network disconnected"),
                        "Expected offline message, got: {msg}"
                    );
                }
                other => panic!("Expected SyncOutcome::Failed, got {other:?}"),
            }

            // Verify offline outcome was persisted to sync metadata atomically
            let meta = engine.get_sync_metadata().await.unwrap().unwrap();
            match meta.outcome {
                SyncOutcome::Failed(msg) => {
                    assert!(msg.contains("Network disconnected"));
                }
                other => panic!("Expected stored SyncOutcome::Failed, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn both_snapshots_404_records_failure() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_both_404.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let app = Router::new()
                .fallback(|| async { (StatusCode::NOT_FOUND, "Not Found").into_response() });
            let base_url = spawn_test_server(app).await;

            let seeder = TmdbExportSeeder::new().with_base_url(base_url);
            let outcome = seeder.sync_catalog(&engine, false).await.unwrap();

            match outcome {
                SyncOutcome::Failed(msg) => {
                    assert!(msg.contains("both today and yesterday returned 404"));
                }
                other => panic!("Expected SyncOutcome::Failed, got {other:?}"),
            }
        }
    }

    mod given_corrupted_payload {
        use super::*;

        #[tokio::test]
        async fn corrupt_non_empty_snapshot_records_failure() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_corrupt.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let app = Router::new()
                .fallback(|| async { (StatusCode::OK, "not json\nalso invalid").into_response() });
            let base_url = spawn_test_server(app).await;

            let seeder = TmdbExportSeeder::new().with_base_url(base_url);
            let outcome = seeder.sync_catalog(&engine, false).await.unwrap();

            match outcome {
                SyncOutcome::Failed(msg) => {
                    assert!(msg.contains("no valid show entries parsed"));
                }
                other => panic!("Expected SyncOutcome::Failed, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn corrupt_gzip_stream_records_failure_without_crashing() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_seeder_corrupt_gz.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            // 0x1f, 0x8b indicates gzip magic header, followed by random corrupt truncated garbage
            let corrupt_gzip_bytes = vec![0x1f, 0x8b, 0x08, 0x00, 0xde, 0xad, 0xbe, 0xef];

            let app = Router::new().fallback({
                let b = corrupt_gzip_bytes.clone();
                move || {
                    let body = b.clone();
                    async move {
                        (
                            StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                            body,
                        )
                            .into_response()
                    }
                }
            });
            let base_url = spawn_test_server(app).await;

            let seeder = TmdbExportSeeder::new().with_base_url(base_url);
            let outcome = seeder.sync_catalog(&engine, false).await.unwrap();

            match outcome {
                SyncOutcome::Failed(msg) => {
                    assert!(
                        msg.contains("gzip decompression failed"),
                        "Expected gzip decompression failure message, got: {msg}"
                    );
                }
                other => panic!("Expected SyncOutcome::Failed, got {other:?}"),
            }
        }
    }
}

mod when_using_mock_tmdb_seeder {
    use super::*;

    #[tokio::test]
    async fn records_call_count_and_returns_success() {
        let mock = MockTmdbSeeder::new();
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_mock_seeder.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        let res = mock.sync_catalog(&engine, false).await;
        assert_eq!(res, Ok(SyncOutcome::Success));
        assert_eq!(mock.call_count(), 1);
    }
}

mod when_configuring_seeder {
    use super::*;

    #[tokio::test]
    async fn customizes_client_and_base_url() {
        let client = reqwest::Client::builder().build().unwrap();
        let seeder = TmdbExportSeeder::default()
            .with_client(client)
            .with_base_url("https://custom.exports.org");
        assert_eq!(seeder.base_url(), "https://custom.exports.org");
    }
}

mod when_delta_diffing {
    use super::*;

    #[tokio::test]
    async fn unchanged_shows_skip_execution_and_fire_zero_fts5_update_triggers() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_delta_skip.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        let pool = engine.pool().await.unwrap();

        // Seed 1 show initially
        let initial_show = shared::models::ShowSearchResult {
            id: "100".into(),
            title: "Game of Thrones".into(),
            release_year: Some(2011),
            overview: Some("Westeros noble families".into()),
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(100.0),
            imdb_id: None,
            tvdb_id: None,
        };
        engine.upsert_shows(&[initial_show]).await.unwrap();

        // Create a tracking table & trigger on shows AFTER UPDATE to monitor updates
        sqlx::query("CREATE TABLE trigger_audit (update_count INTEGER DEFAULT 0)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO trigger_audit VALUES (0)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE TRIGGER test_audit_shows_au AFTER UPDATE ON shows BEGIN UPDATE trigger_audit SET update_count = update_count + 1; END;")
            .execute(&pool)
            .await
            .unwrap();

        // Run sync_catalog with exact same title: "Game of Thrones"
        let fixed_ts = 1789560000;
        let today_date = format_date_tmdb(fixed_ts);
        let route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");
        let dump = "{\"id\":100,\"name\":\"Game of Thrones\",\"popularity\":100.0}\n";
        let compressed = compress_to_gzip(dump);

        let app = Router::new().route(
            &route,
            get(move || {
                let b = compressed.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                        b,
                    )
                        .into_response()
                }
            }),
        );
        let base_url = spawn_test_server(app).await;
        let seeder = TmdbExportSeeder::new()
            .with_base_url(base_url)
            .with_clock(move || fixed_ts);

        // Force sync so cooldown is bypassed
        let outcome = seeder.sync_catalog(&engine, true).await.unwrap();
        assert_eq!(outcome, SyncOutcome::Success);

        // Verify update trigger fired ZERO times for the unchanged row!
        let audit_count: (i64,) = sqlx::query_as("SELECT update_count FROM trigger_audit")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            audit_count.0, 0,
            "Unchanged show must NOT trigger an update!"
        );

        // Verify FTS search still finds the show
        let found = engine.search_shows("Thrones").await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "100");
    }

    #[tokio::test]
    async fn changed_show_title_is_detected_and_atomically_updates_fts5_index() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_delta_update.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        // Seed 1 show initially with old title
        let initial_show = shared::models::ShowSearchResult {
            id: "200".into(),
            title: "Original Title".into(),
            release_year: Some(2020),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(50.0),
            imdb_id: None,
            tvdb_id: None,
        };
        engine.upsert_shows(&[initial_show]).await.unwrap();

        // Verify FTS finds "Original"
        assert_eq!(engine.search_shows("Original").await.unwrap().len(), 1);

        // Run sync_catalog with new title: "Brand New Revamped Title"
        let fixed_ts = 1789560000;
        let today_date = format_date_tmdb(fixed_ts);
        let route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");
        let dump = "{\"id\":200,\"name\":\"Brand New Revamped Title\",\"popularity\":60.0}\n";
        let compressed = compress_to_gzip(dump);

        let app = Router::new().route(
            &route,
            get(move || {
                let b = compressed.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                        b,
                    )
                        .into_response()
                }
            }),
        );
        let base_url = spawn_test_server(app).await;
        let seeder = TmdbExportSeeder::new()
            .with_base_url(base_url)
            .with_clock(move || fixed_ts);

        let outcome = seeder.sync_catalog(&engine, true).await.unwrap();
        assert_eq!(outcome, SyncOutcome::Success);

        // Old title is no longer in FTS
        assert_eq!(engine.search_shows("Original").await.unwrap().len(), 0);

        // New title is indexed in FTS
        let found = engine.search_shows("Revamped").await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "200");
        assert_eq!(found[0].title, "Brand New Revamped Title");
    }

    #[tokio::test]
    async fn chunked_upsert_handles_large_batches_over_500_records() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_chunked_500.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        // Create 1200 shows (> 2 chunks of 500)
        let shows: Vec<shared::models::ShowSearchResult> = (1..=1200)
            .map(|i| shared::models::ShowSearchResult {
                id: format!("bulk_{i}"),
                title: format!("Bulk Show {i}"),
                release_year: Some(2025),
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: Some(i as f64),
                imdb_id: None,
                tvdb_id: None,
            })
            .collect();

        engine.upsert_shows(&shows).await.unwrap();

        let stats = engine.get_catalog_stats().await.unwrap();
        assert_eq!(stats.total_shows, 1200);

        // Verify top popular unhydrated shows selects bulk_1200 first
        let unhydrated: Vec<String> = engine
            .get_shows_needing_hydration(3)
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(unhydrated, vec!["bulk_1200", "bulk_1199", "bulk_1198"]);
    }

    #[tokio::test]
    async fn rejects_concurrent_sync_with_conflict_error_and_resets_flag() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_concurrent_seeder.db");
        let engine = Arc::new(SqliteEngine::new(&db_path));
        engine.initialize().await.unwrap();

        let fixed_ts = 1789560000;
        let today_date = format_date_tmdb(fixed_ts);
        let route = format!("/p/exports/tv_series_ids_{today_date}.json.gz");
        let dump = "{\"id\":10,\"name\":\"Slow Show\",\"popularity\":10.0}\n";
        let compressed = compress_to_gzip(dump);

        let (entered_tx, mut entered_rx) = tokio::sync::mpsc::channel::<()>(1);
        let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
        let release_rx = Arc::new(tokio::sync::Mutex::new(Some(release_rx)));

        let app = Router::new().route(
            &route,
            get(move || {
                let b = compressed.clone();
                let entered_tx = entered_tx.clone();
                let release_rx = release_rx.clone();
                async move {
                    let _ = entered_tx.send(()).await;
                    if let Some(rx) = release_rx.lock().await.take() {
                        let _ = rx.await;
                    }
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
                        b,
                    )
                        .into_response()
                }
            }),
        );
        let base_url = spawn_test_server(app).await;
        let seeder = Arc::new(
            TmdbExportSeeder::new()
                .with_base_url(base_url)
                .with_clock(move || fixed_ts),
        );

        assert!(!seeder.is_syncing());

        let seeder_clone = seeder.clone();
        let engine_clone = engine.clone();
        let handle =
            tokio::spawn(async move { seeder_clone.sync_catalog(&*engine_clone, true).await });

        // Wait until seeder enters the request handler
        entered_rx.recv().await.unwrap();
        assert!(seeder.is_syncing());

        // Concurrent sync call must return Conflict
        let conflict_res = seeder.sync_catalog(&*engine, true).await;
        assert!(matches!(conflict_res, Err(EngineError::Conflict(_))));

        // Release the first sync
        let _ = release_tx.send(());
        let first_res = handle.await.unwrap();
        assert_eq!(first_res.unwrap(), SyncOutcome::Success);

        // After completion, is_syncing must be false
        assert!(!seeder.is_syncing());
    }
}
