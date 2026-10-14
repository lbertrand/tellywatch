use axum::body::Body;
use axum::http::{Request, StatusCode};
use backend::{create_router, ServerState};
use engine::traits::WatchlistStore;
use engine::{MockWatchlistStore, SqliteEngine, StorageEngine};
use http_body_util::BodyExt;
use shared::models::{EpisodeRecord, SeasonSummary, ShowProgress, UpNextEpisode, WatchlistEntry};
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn test_watchlist_routes_with_mock_store() {
    let mock_watchlist = Arc::new(MockWatchlistStore::new());
    mock_watchlist.add_to_watchlist("show-100").await.unwrap();

    let episodes = vec![
        EpisodeRecord {
            show_id: "show-100".into(),
            season_number: 1,
            episode_number: 1,
            name: "Episode 1".into(),
            air_date: Some("2026-01-01".into()),
            overview: None,
        },
        EpisodeRecord {
            show_id: "show-100".into(),
            season_number: 1,
            episode_number: 2,
            name: "Episode 2".into(),
            air_date: Some("2026-01-08".into()),
            overview: None,
        },
    ];
    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 2,
        name: "Season 1".into(),
    }];
    mock_watchlist
        .upsert_seasons_and_episodes_bulk("show-100", &seasons, &episodes)
        .await
        .unwrap();

    let engine = Arc::new(engine::MockStorageEngine::new());
    let state = ServerState::with_engine(engine).with_watchlist_store(mock_watchlist.clone());
    let app = create_router(state);

    // 1. GET /api/v1/watchlist
    let req = Request::builder()
        .uri("/api/v1/watchlist")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<WatchlistEntry> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].show_id, "show-100");
    assert_eq!(entries[0].progress.total_episodes, 2);
    assert_eq!(entries[0].progress.watched_episodes, 0);

    // 2. POST /api/v1/watch/episode -> mark S01E01 watched
    let req = Request::builder()
        .uri("/api/v1/watch/episode")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "show-100",
                "season_number": 1,
                "episode_number": 1,
                "watched": true
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(progress.total_episodes, 2);
    assert_eq!(progress.watched_episodes, 1);
    assert_eq!(progress.percentage, 50.0);
    assert_eq!(
        progress.up_next,
        Some(UpNextEpisode {
            season_number: 1,
            episode_number: 2,
            title: "Episode 2".into(),
            air_date: Some("2026-01-08".into()),
        })
    );

    // 3. GET /api/v1/shows/show-100/progress
    let req = Request::builder()
        .uri("/api/v1/shows/show-100/progress")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(progress.watched_episodes, 1);

    // 4. POST /api/v1/watch/season -> mark season 1 watched
    let req = Request::builder()
        .uri("/api/v1/watch/season")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "show-100",
                "season_number": 1,
                "watched": true
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(progress.watched_episodes, 2);
    assert_eq!(progress.percentage, 100.0);
    assert!(progress.is_completed);
    assert_eq!(progress.up_next, None);

    // 5. POST /api/v1/watch/reset -> reset show progress
    let req = Request::builder()
        .uri("/api/v1/watch/reset")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "show-100"
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(progress.watched_episodes, 0);
    assert_eq!(progress.percentage, 0.0);
    assert!(!progress.is_completed);

    // 6. POST /api/v1/watchlist/show-200 -> adds show to watchlist
    let req = Request::builder()
        .uri("/api/v1/watchlist/show-200")
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 7. DELETE /api/v1/watchlist/show-100 -> removes show from watchlist
    let req = Request::builder()
        .uri("/api/v1/watchlist/show-100")
        .method("DELETE")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Verification that show-100 is removed and show-200 is present
    let req = Request::builder()
        .uri("/api/v1/watchlist")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<WatchlistEntry> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].show_id, "show-200");
}

#[tokio::test]
async fn test_watchlist_routes_with_sqlite_engine_e2e() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_watchlist_e2e.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    // Insert show and episodes in SQLite directly
    let pool = sqlite_engine.pool().await.unwrap();
    sqlx::query("INSERT INTO shows (id, title) VALUES (?, ?)")
        .bind("show-real-1")
        .bind("Real Show 1")
        .execute(&pool)
        .await
        .unwrap();

    let episodes = vec![
        EpisodeRecord {
            show_id: "show-real-1".into(),
            season_number: 1,
            episode_number: 1,
            name: "Real Ep 1".into(),
            air_date: Some("2026-03-01".into()),
            overview: None,
        },
        EpisodeRecord {
            show_id: "show-real-1".into(),
            season_number: 1,
            episode_number: 2,
            name: "Real Ep 2".into(),
            air_date: Some("2026-03-08".into()),
            overview: None,
        },
    ];
    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 2,
        name: "Season 1".into(),
    }];
    sqlite_engine
        .upsert_seasons_and_episodes_bulk("show-real-1", &seasons, &episodes)
        .await
        .unwrap();

    let state = ServerState::new(
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        Arc::new(engine::MockConfigStore::new()),
        Arc::new(engine::MockTmdbValidator::new(true)),
        Arc::new(engine::MockScheduleProvider::new()),
        Arc::new(engine::shell::MockMetadataProvider::new()),
    )
    .with_watchlist_store(sqlite_engine.clone());

    let app = create_router(state);

    // Add to watchlist via POST /api/v1/watchlist/show-real-1
    let req = Request::builder()
        .uri("/api/v1/watchlist/show-real-1")
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Verify GET /api/v1/watchlist
    let req = Request::builder()
        .uri("/api/v1/watchlist")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<WatchlistEntry> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].show_id, "show-real-1");
    assert_eq!(entries[0].title, "Real Show 1");
    assert_eq!(entries[0].progress.total_episodes, 2);
    assert_eq!(entries[0].progress.watched_episodes, 0);

    // Toggle episode watch
    let req = Request::builder()
        .uri("/api/v1/watch/episode")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "show-real-1",
                "season_number": 1,
                "episode_number": 1,
                "watched": true
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(progress.watched_episodes, 1);
    assert_eq!(progress.percentage, 50.0);
    assert_eq!(
        progress.up_next,
        Some(UpNextEpisode {
            season_number: 1,
            episode_number: 2,
            title: "Real Ep 2".into(),
            air_date: Some("2026-03-08".into()),
        })
    );
}

#[tokio::test]
async fn test_watchlist_routes_bad_requests() {
    let mock_watchlist = Arc::new(MockWatchlistStore::new());
    let engine = Arc::new(engine::MockStorageEngine::new());
    let state = ServerState::with_engine(engine).with_watchlist_store(mock_watchlist.clone());
    let app = create_router(state);

    // 1. Whitespace show_id in toggle_episode_watch
    let req = Request::builder()
        .uri("/api/v1/watch/episode")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "   ",
                "season_number": 1,
                "episode_number": 1,
                "watched": true
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 2. Whitespace show_id in toggle_season_watch
    let req = Request::builder()
        .uri("/api/v1/watch/season")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "   ",
                "season_number": 1,
                "watched": true
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 3. Whitespace show_id in reset_watch
    let req = Request::builder()
        .uri("/api/v1/watch/reset")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "   "
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 4. Whitespace show_id in add_to_watchlist
    let req = Request::builder()
        .uri("/api/v1/watchlist/%20")
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 5. Whitespace show_id in remove_from_watchlist
    let req = Request::builder()
        .uri("/api/v1/watchlist/%20")
        .method("DELETE")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 6. Whitespace show_id in get_show_progress
    let req = Request::builder()
        .uri("/api/v1/shows/%20/progress")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_watchlist_routes_internal_server_error() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("uninit_watchlist_routes.db");
    // Do NOT initialize sqlite_engine so operations return error
    let uninit_engine = Arc::new(SqliteEngine::new(&db_path));

    let state = ServerState::new(
        uninit_engine.clone(),
        uninit_engine.clone(),
        uninit_engine.clone(),
        Arc::new(engine::MockConfigStore::new()),
        Arc::new(engine::MockTmdbValidator::new(true)),
        Arc::new(engine::MockScheduleProvider::new()),
        Arc::new(engine::shell::MockMetadataProvider::new()),
    )
    .with_watchlist_store(uninit_engine.clone());

    let app = create_router(state);

    // 1. GET /api/v1/watchlist -> 500
    let req = Request::builder()
        .uri("/api/v1/watchlist")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 2. POST /api/v1/watchlist/show-1 -> 500
    let req = Request::builder()
        .uri("/api/v1/watchlist/show-1")
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 3. DELETE /api/v1/watchlist/show-1 -> 500
    let req = Request::builder()
        .uri("/api/v1/watchlist/show-1")
        .method("DELETE")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 4. GET /api/v1/shows/show-1/progress -> 500
    let req = Request::builder()
        .uri("/api/v1/shows/show-1/progress")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 5. POST /api/v1/watch/episode -> 500
    let req = Request::builder()
        .uri("/api/v1/watch/episode")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "show-1",
                "season_number": 1,
                "episode_number": 1,
                "watched": true
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 6. POST /api/v1/watch/season -> 500
    let req = Request::builder()
        .uri("/api/v1/watch/season")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "show-1",
                "season_number": 1,
                "watched": true
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 7. POST /api/v1/watch/reset -> 500
    let req = Request::builder()
        .uri("/api/v1/watch/reset")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&serde_json::json!({
                "show_id": "show-1"
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
}
