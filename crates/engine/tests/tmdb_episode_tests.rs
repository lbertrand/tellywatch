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

#[tokio::test]
async fn test_prefetch_catalog_batch_cycle_success() {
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
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let prefetcher = EpisodePrefetcher::new()
        .with_base_url(format!("http://{addr}/3"))
        .with_rate_limit_delay(Duration::from_millis(0))
        .with_concurrency(2);

    let outcome: EpisodeBatchOutcome = prefetcher.run_batch_cycle(&*engine, 10).await.unwrap();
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

#[tokio::test]
async fn test_priority_watchlist_prefetch() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("episodes_priority_test.db");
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
            get(|AxumPath((_id, season_num)): AxumPath<(String, u32)>| async move {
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
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    tokio::spawn(async move {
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
    assert_eq!(outcome.shows_processed, 1);
    assert_eq!(outcome.episodes_stored, 1);

    let progress = engine
        .get_show_progress("priority-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(progress.total_episodes, 1);
}

#[tokio::test]
async fn test_terminal_404_marks_unavailable_without_failing_batch() {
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
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let prefetcher = EpisodePrefetcher::new()
        .with_base_url(format!("http://{addr}/3"))
        .with_rate_limit_delay(Duration::from_millis(0));

    let outcome = prefetcher.run_batch_cycle(&*engine, 5).await.unwrap();
    assert_eq!(outcome.shows_processed, 1);
    assert_eq!(outcome.unavailable, 1);

    // Verify episodes_status is marked Unavailable
    let row: (i64,) = sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'ghost-show'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.0, EpisodeSyncStatus::Unavailable.as_db_value());
}

#[tokio::test]
async fn test_network_offline_returns_offline_queued() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("episodes_offline_test.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT INTO shows (id, title, popularity, episodes_status) VALUES ('offline-1', 'Offline Show', 10.0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Use a port where nothing is listening
    let prefetcher = EpisodePrefetcher::new()
        .with_base_url("http://127.0.0.1:54321/3")
        .with_rate_limit_delay(Duration::from_millis(0));

    let outcome = prefetcher
        .prefetch_show_episodes(&*engine, "offline-1")
        .await
        .unwrap();
    assert_eq!(outcome, EpisodePrefetchOutcome::OfflineQueued);

    // Verify status remains Pending (0)
    let row: (i64,) = sqlx::query_as("SELECT episodes_status FROM shows WHERE id = 'offline-1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.0, EpisodeSyncStatus::Pending.as_db_value());
}

#[tokio::test]
async fn test_builder_defaults_and_api_key_resolution() {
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
