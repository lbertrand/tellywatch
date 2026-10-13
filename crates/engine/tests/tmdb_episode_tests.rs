use axum::extract::Path as AxumPath;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use engine::sqlite::SqliteEngine;
use engine::tmdb::episodes::EpisodePrefetcher;
use engine::traits::{ConfigStore, StorageEngine, WatchlistStore};
use shared::models::{EpisodeBatchOutcome, EpisodePrefetchOutcome, EpisodeSyncStatus};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

mod when_prefetching_episodes_in_batch {
    use super::*;

    mod given_catalog_shows_with_pending_episodes {
        use super::*;

        #[tokio::test]
        async fn it_fetches_and_persists_all_episodes_in_sqlite() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_catalog_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('1399', 'Game of Thrones', 100.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(|AxumPath(id): AxumPath<String>| async move {
                        Json(serde_json::json!({
                            "id": id,
                            "name": "Game of Thrones",
                            "seasons": [
                                {
                                    "season_number": 1,
                                    "name": "Season 1",
                                    "episode_count": 2
                                }
                            ]
                        }))
                    }),
                )
                .route(
                    "/3/tv/{id}/season/{season_number}",
                    get(
                        |AxumPath((_id, season_num)): AxumPath<(String, u32)>| async move {
                            Json(serde_json::json!({
                                "id": 1234,
                                "season_number": season_num,
                                "name": format!("Season {season_num}"),
                                "episodes": [
                                    {
                                        "id": 101,
                                        "episode_number": 1,
                                        "name": "Winter Is Coming",
                                        "overview": "Ned Stark is visited by the King.",
                                        "air_date": "2011-04-17"
                                    },
                                    {
                                        "id": 102,
                                        "episode_number": 2,
                                        "name": "The Kingsroad",
                                        "overview": "Bran begins his recovery.",
                                        "air_date": "2011-04-24"
                                    }
                                ]
                            }))
                        },
                    ),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0))
                .with_concurrency(2);

            let outcome: EpisodeBatchOutcome =
                prefetcher.run_batch_cycle(&*engine, 10).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 1);
            assert_eq!(outcome.episodes_stored, 2);

            let progress = engine.get_show_progress("1399").await.unwrap().unwrap();
            assert_eq!(progress.total_episodes, 2);

            // Verify episodes_status is updated to Completed in sqlite
            let row: (i64,) = sqlx::query_as("SELECT episodes_status FROM shows WHERE id = '1399'")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(row.0, EpisodeSyncStatus::Completed.as_db_value());
        }
    }

    mod given_network_offline {
        use super::*;

        #[tokio::test]
        async fn it_skips_and_retains_pending_status_in_batch_cycle() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_offline_batch_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('offline-batch-1', 'Offline Batch Show', 10.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            // Use a port where nothing is listening
            let prefetcher = EpisodePrefetcher::new()
                .with_base_url("http://127.0.0.1:54321/3")
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher.run_batch_cycle(&*engine, 5).await.unwrap();
            assert_eq!(outcome.shows_processed, 0);
            assert_eq!(outcome.skipped, 1);

            // Verify status remains Pending (0)
            let row: (i64,) =
                sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'offline-batch-1'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(row.0, EpisodeSyncStatus::Pending.as_db_value());
        }

        #[tokio::test]
        async fn it_returns_offline_queued_on_individual_fetch() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_offline_single_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('offline-single-1', 'Offline Single Show', 10.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url("http://127.0.0.1:54321/3")
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher
                .prefetch_show_episodes(&*engine, "offline-single-1")
                .await
                .unwrap();
            assert_eq!(outcome, EpisodePrefetchOutcome::OfflineQueued);

            let row: (i64,) =
                sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'offline-single-1'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(row.0, EpisodeSyncStatus::Pending.as_db_value());
        }
    }
}

mod when_handling_priority_queue {
    use super::*;

    mod given_single_watchlist_show {
        use super::*;

        #[tokio::test]
        async fn it_processes_priority_show_immediately() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_priority_single_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('priority-1', 'Breaking Bad', 95.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(|AxumPath(id): AxumPath<String>| async move {
                        Json(serde_json::json!({
                            "id": id,
                            "name": "Breaking Bad",
                            "seasons": [
                                {
                                    "season_number": 1,
                                    "name": "Season 1",
                                    "episode_count": 1
                                }
                            ]
                        }))
                    }),
                )
                .route(
                    "/3/tv/{id}/season/{season_number}",
                    get(
                        |AxumPath((_id, season_num)): AxumPath<(String, u32)>| async move {
                            Json(serde_json::json!({
                                "id": 5678,
                                "season_number": season_num,
                                "name": format!("Season {season_num}"),
                                "episodes": [
                                    {
                                        "id": 201,
                                        "episode_number": 1,
                                        "name": "Pilot",
                                        "overview": "A high school chemistry teacher diagnosed with cancer.",
                                        "air_date": "2008-01-20"
                                    }
                                ]
                            }))
                        },
                    ),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0))
                .with_concurrency(2);

            // Queue priority show
            prefetcher
                .priority_sender()
                .send("priority-1".to_string())
                .await
                .unwrap();

            let outcome = prefetcher.run_batch_cycle(&*engine, 10).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 1);
            assert_eq!(outcome.episodes_stored, 1);

            let progress = engine
                .get_show_progress("priority-1")
                .await
                .unwrap()
                .unwrap();
            assert_eq!(progress.total_episodes, 1);
        }
    }

    mod given_competing_watchlist_and_catalog_shows {
        use super::*;

        #[tokio::test]
        async fn it_processes_priority_shows_ahead_of_catalog_sweep() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_competing_queue_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();

            // Insert 2 background catalog shows missing episodes (popularity 100, 90)
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('catalog-show-1', 'Catalog Show 1', 100.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('catalog-show-2', 'Catalog Show 2', 90.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            // Insert 1 priority watchlist show (lower popularity 10.0, would be last in catalog query order)
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('priority-show-1', 'Priority Show 1', 10.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            // Track request order across TMDB endpoints
            let call_order = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
            let call_order_clone = call_order.clone();

            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(move |AxumPath(id): AxumPath<String>| {
                        let order = call_order_clone.clone();
                        async move {
                            order.lock().await.push(id.clone());
                            Json(serde_json::json!({
                                "id": id,
                                "name": format!("Show {id}"),
                                "seasons": [
                                    {
                                        "season_number": 1,
                                        "name": "Season 1",
                                        "episode_count": 1
                                    }
                                ]
                            }))
                        }
                    }),
                )
                .route(
                    "/3/tv/{id}/season/{season_number}",
                    get(
                        |AxumPath((id, season_num)): AxumPath<(String, u32)>| async move {
                            Json(serde_json::json!({
                                "id": 9999,
                                "season_number": season_num,
                                "name": format!("Season {season_num}"),
                                "episodes": [
                                    {
                                        "id": 8888,
                                        "episode_number": 1,
                                        "name": format!("Episode for {id}"),
                                        "overview": "Overview",
                                        "air_date": "2024-01-01"
                                    }
                                ]
                            }))
                        },
                    ),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0))
                .with_concurrency(1); // Concurrency 1 enforces strict deterministic processing

            // Queue the priority show onto priority channel
            prefetcher
                .priority_sender()
                .send("priority-show-1".to_string())
                .await
                .unwrap();

            // Run batch cycle with limit of 3 shows (1 priority + 2 catalog shows)
            let outcome = prefetcher.run_batch_cycle(&*engine, 3).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 3);
            assert_eq!(outcome.episodes_stored, 3);

            let recorded_calls = call_order.lock().await.clone();
            assert!(
                !recorded_calls.is_empty(),
                "Expected TMDB calls to be recorded"
            );

            // BDD EARS proof: Priority show MUST be requested first ahead of background catalog shows
            assert_eq!(
                recorded_calls[0], "priority-show-1",
                "Priority show must be fetched FIRST ahead of background catalog shows: {:?}",
                recorded_calls
            );

            // Verify all 3 shows completed their episodes in SQLite
            for id in &["priority-show-1", "catalog-show-1", "catalog-show-2"] {
                let row: (i64,) = sqlx::query_as("SELECT episodes_status FROM shows WHERE id = $1")
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                assert_eq!(
                    row.0,
                    EpisodeSyncStatus::Completed.as_db_value(),
                    "Show {id} status should be Completed"
                );
            }
        }
    }
}

mod when_encountering_errors {
    use super::*;

    mod given_terminal_404 {
        use super::*;

        #[tokio::test]
        async fn it_marks_episodes_status_unavailable_without_failing_batch() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_404_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('ghost-show', 'Ghost', 10.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new().route("/3/tv/{id}", get(|| async { StatusCode::NOT_FOUND }));

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher.run_batch_cycle(&*engine, 5).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 1);
            assert_eq!(outcome.unavailable, 1);

            // Verify episodes_status is marked Unavailable
            let row: (i64,) =
                sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'ghost-show'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(row.0, EpisodeSyncStatus::Unavailable.as_db_value());
        }
        #[tokio::test]
        async fn it_handles_season_404_gracefully_and_stores_available_seasons() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_season_404_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('partial-show', 'Partial Show', 50.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new()
                .route(
                    "/3/tv/{id}",
                    get(|AxumPath(id): AxumPath<String>| async move {
                        Json(serde_json::json!({
                            "id": id,
                            "name": "Partial Show",
                            "seasons": [
                                { "season_number": 1, "name": "Season 1", "episode_count": 1 },
                                { "season_number": 2, "name": "Season 2", "episode_count": 1 }
                            ]
                        }))
                    }),
                )
                .route(
                    "/3/tv/{id}/season/{season_number}",
                    get(
                        |AxumPath((_id, season_num)): AxumPath<(String, u32)>| async move {
                            if season_num == 1 {
                                (
                                    StatusCode::OK,
                                    Json(serde_json::json!({
                                        "id": 111,
                                        "season_number": 1,
                                        "name": "Season 1",
                                        "episodes": [
                                            {
                                                "id": 1001,
                                                "episode_number": 1,
                                                "name": "Ep 1",
                                                "air_date": "2023-01-01",
                                                "overview": "First"
                                            }
                                        ]
                                    })),
                                )
                            } else {
                                (
                                    StatusCode::NOT_FOUND,
                                    Json(serde_json::json!({ "status_message": "Not found" })),
                                )
                            }
                        },
                    ),
                );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher
                .prefetch_show_episodes(&*engine, "partial-show")
                .await
                .unwrap();
            server.abort();

            assert_eq!(
                outcome,
                EpisodePrefetchOutcome::Success { episodes_stored: 1 }
            );
            let progress = engine
                .get_show_progress("partial-show")
                .await
                .unwrap()
                .unwrap();
            assert_eq!(progress.total_episodes, 1);
        }

        #[tokio::test]
        async fn it_handles_empty_or_zero_limit_in_batch_cycle_cleanly() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_zero_limit_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url("http://127.0.0.1:54321/3")
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher.run_batch_cycle(&*engine, 0).await.unwrap();
            assert_eq!(outcome.shows_processed, 0);
            assert_eq!(outcome.episodes_stored, 0);
        }
    }
}

mod when_configuring_prefetcher {
    use super::*;

    mod given_custom_config_store {
        use super::*;

        #[tokio::test]
        async fn it_resolves_api_key_and_concurrency_correctly() {
            let config_store = Arc::new(engine::config::MockConfigStore::new());
            config_store
                .set_tmdb_api_key("dynamic-key-123")
                .await
                .unwrap();

            let prefetcher = EpisodePrefetcher::new()
                .with_config_store(config_store)
                .with_concurrency(6);

            assert_eq!(prefetcher.concurrency(), 6);
            assert_eq!(
                prefetcher.resolve_api_key().await,
                Some("dynamic-key-123".to_string())
            );
        }
    }

    mod given_builder_customizations {
        use super::*;

        #[tokio::test]
        async fn it_configures_client_api_key_and_rate_limit_delay() {
            let custom_client = reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap();

            let prefetcher = EpisodePrefetcher::default()
                .with_client(custom_client)
                .with_api_key("direct-api-key")
                .with_rate_limit_delay(Duration::from_millis(50));

            assert_eq!(prefetcher.rate_limit_delay(), Duration::from_millis(50));
            assert_eq!(
                prefetcher.resolve_api_key().await,
                Some("direct-api-key".to_string())
            );
        }
    }
}

mod when_prefetching_with_http_statuses {
    use super::*;

    mod given_rate_limited_or_server_error_status {
        use super::*;

        #[tokio::test]
        async fn it_returns_offline_queued_on_429_too_many_requests() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_429_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let app = Router::new().route(
                "/3/tv/{id}",
                get(|| async { StatusCode::TOO_MANY_REQUESTS }),
            );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher
                .prefetch_show_episodes(&*engine, "429-show")
                .await
                .unwrap();
            server.abort();

            assert_eq!(outcome, EpisodePrefetchOutcome::OfflineQueued);
        }

        #[tokio::test]
        async fn it_returns_offline_queued_on_500_server_error() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_500_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let app = Router::new().route(
                "/3/tv/{id}",
                get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
            );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher
                .prefetch_show_episodes(&*engine, "500-show")
                .await
                .unwrap();
            server.abort();

            assert_eq!(outcome, EpisodePrefetchOutcome::OfflineQueued);
        }

        #[tokio::test]
        async fn it_marks_unavailable_on_other_client_error_400() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_400_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('400-show', 'Client Error Show', 10.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new().route("/3/tv/{id}", get(|| async { StatusCode::BAD_REQUEST }));

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher
                .prefetch_show_episodes(&*engine, "400-show")
                .await
                .unwrap();
            server.abort();

            assert_eq!(outcome, EpisodePrefetchOutcome::Unavailable);

            let row: (i64,) =
                sqlx::query_as("SELECT episodes_status FROM shows WHERE id = '400-show'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(row.0, EpisodeSyncStatus::Unavailable.as_db_value());
        }
    }
}

mod when_handling_batch_queue_permutations {
    use super::*;

    mod given_priority_queue_diverse_outcomes {
        use super::*;

        #[tokio::test]
        async fn it_handles_priority_unavailable_offline_and_error_branches() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_priority_diverse_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('p-unavail', 'Unavail', 10.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new().route(
                "/3/tv/{id}",
                get(|AxumPath(id): AxumPath<String>| async move {
                    if id == "p-unavail" {
                        StatusCode::NOT_FOUND
                    } else if id == "p-offline" {
                        StatusCode::TOO_MANY_REQUESTS
                    } else {
                        // Return invalid JSON or broken structure
                        StatusCode::OK
                    }
                }),
            );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            prefetcher
                .priority_sender()
                .send("p-unavail".to_string())
                .await
                .unwrap();
            prefetcher
                .priority_sender()
                .send("p-offline".to_string())
                .await
                .unwrap();

            let outcome = prefetcher.run_batch_cycle(&*engine, 5).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 1);
            assert_eq!(outcome.unavailable, 1);
            assert_eq!(outcome.skipped, 1);
        }
    }

    mod given_catalog_sweep_diverse_outcomes {
        use super::*;

        #[tokio::test]
        async fn it_handles_catalog_sweep_unavailable_and_error_branches() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("episodes_catalog_diverse_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('c-unavail', 'Catalog Unavail', 100.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('c-offline', 'Catalog Offline', 90.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new().route(
                "/3/tv/{id}",
                get(|AxumPath(id): AxumPath<String>| async move {
                    if id == "c-unavail" {
                        StatusCode::NOT_FOUND
                    } else {
                        StatusCode::TOO_MANY_REQUESTS
                    }
                }),
            );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher.run_batch_cycle(&*engine, 5).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 1);
            assert_eq!(outcome.unavailable, 1);
            assert_eq!(outcome.skipped, 1);
        }

        #[tokio::test]
        async fn it_handles_catalog_sweep_invalid_json_payload_error() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir
                .path()
                .join("episodes_catalog_invalid_json_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('c-invalid-json', 'Invalid JSON Show', 100.0, 0)",
            )
            .execute(&pool)
            .await
            .unwrap();

            // Return invalid JSON payload
            let app = Router::new().route(
                "/3/tv/{id}",
                get(|| async {
                    (
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        "not valid json at all",
                    )
                }),
            );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            let outcome = prefetcher.run_batch_cycle(&*engine, 5).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 0);
            assert_eq!(outcome.skipped, 1);
        }

        #[tokio::test]
        async fn it_handles_priority_queue_invalid_json_payload_error() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir
                .path()
                .join("episodes_priority_invalid_json_test.db");
            let engine = Arc::new(SqliteEngine::new(&db_path));
            engine.initialize().await.unwrap();

            // Return invalid JSON payload
            let app = Router::new().route(
                "/3/tv/{id}",
                get(|| async {
                    (
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        "not valid json at all",
                    )
                }),
            );

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr: SocketAddr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let prefetcher = EpisodePrefetcher::new()
                .with_base_url(format!("http://{addr}/3"))
                .with_rate_limit_delay(Duration::from_millis(0));

            prefetcher
                .priority_sender()
                .send("p-invalid-json".to_string())
                .await
                .unwrap();

            let outcome = prefetcher.run_batch_cycle(&*engine, 5).await.unwrap();
            server.abort();

            assert_eq!(outcome.shows_processed, 0);
            assert_eq!(outcome.skipped, 1);
        }
    }
}
