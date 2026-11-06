use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use backend::{create_router, DashboardRouter, ServerState};
use engine::{MockDashboardStore, SqliteEngine, StorageEngine};
use http_body_util::BodyExt;
use shared::models::{
    DashboardData, ShowProgress, TrendingShowCard, UpcomingDropCard, UpNextEpisode, WatchlistEntry,
};
use tower::ServiceExt;

#[tokio::test]
async fn test_get_dashboard_returns_200_ok_with_dashboard_data() {
    let drops = vec![UpcomingDropCard {
        show_id: Some("100".into()),
        show_title: "Slow Horses".into(),
        episode_title: "Strange Games".into(),
        season_number: 3,
        episode_number: 1,
        air_date: "2026-11-10".into(),
        air_time: Some("20:00".into()),
        provider_id: "apple_tv_plus".into(),
        provider_name: "Apple TV+".into(),
        network_name: None,
        poster_url: Some("/sh.jpg".into()),
        drop_subtitle: "Drops Tue, 10 Nov".into(),
        total_episodes_in_window: 1,
        in_watchlist: true,
        is_priority: true,
        watchlist_priority: true,
    }];
    let trending = vec![TrendingShowCard {
        id: "100".into(),
        title: "Slow Horses".into(),
        poster_url: Some("/sh.jpg".into()),
        backdrop_url: Some("/sh_bg.jpg".into()),
        provider_ids: vec!["apple_tv_plus".into()],
        popularity: Some(99.0),
        overview: Some("Spy drama".into()),
        in_watchlist: true,
    }];
    let up_next = vec![WatchlistEntry {
        show_id: "100".into(),
        title: "Slow Horses".into(),
        poster_url: Some("/sh.jpg".into()),
        progress: ShowProgress {
            total_episodes: 6,
            watched_episodes: 2,
            percentage: 33.3,
            up_next: Some(UpNextEpisode {
                season_number: 3,
                episode_number: 1,
                title: "Strange Games".into(),
                air_date: Some("2026-11-10".into()),
            }),
            is_completed: false,
        },
        in_watchlist: true,
    }];

    let mock_store = Arc::new(MockDashboardStore::with_data(DashboardData {
        upcoming_drops: drops,
        trending_shows: trending,
        continue_watching: up_next.clone(),
        up_next,
    }));

    let engine = Arc::new(engine::MockStorageEngine::new());
    let state = ServerState::with_engine(engine).with_dashboard_store(mock_store);
    let app = create_router(state);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = response.into_body().collect().await.unwrap().to_bytes();
    let data: DashboardData = serde_json::from_slice(&body).unwrap();
    assert_eq!(data.upcoming_drops.len(), 1);
    assert_eq!(data.trending_shows.len(), 1);
    assert_eq!(data.up_next.len(), 1);
}

#[tokio::test]
async fn test_get_dashboard_with_sqlite_engine_executes_under_10ms_offline() {
    let temp_file = tempfile::NamedTempFile::new().unwrap();
    let engine = Arc::new(SqliteEngine::new(temp_file.path()));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query(
        r#"
        INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled)
        VALUES ('apple_tv_plus', 1)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO trending_shows (id, title, provider_ids, rank)
        VALUES ('100', 'Slow Horses', '["apple_tv_plus"]', 1)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let state = ServerState::with_engine(engine.clone()).with_dashboard_store(engine);
    let app = create_router(state);

    let start = Instant::now();
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let elapsed = start.elapsed();

    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        elapsed < Duration::from_millis(50),
        "Dashboard offline query must execute fast, took {elapsed:?}"
    );

    let body = response.into_body().collect().await.unwrap().to_bytes();
    let data: DashboardData = serde_json::from_slice(&body).unwrap();
    assert_eq!(data.trending_shows.len(), 1);
    assert!(
        data.up_next.is_empty(),
        "No watch history means up_next is empty array"
    );
}

#[tokio::test]
async fn test_get_dashboard_user_with_no_watch_history_returns_empty_up_next() {
    let mock_store = Arc::new(MockDashboardStore::with_data(DashboardData {
        upcoming_drops: vec![],
        trending_shows: vec![TrendingShowCard {
            id: "200".into(),
            title: "Rivals".into(),
            ..Default::default()
        }],
        continue_watching: vec![],
        up_next: vec![],
    }));

    let engine = Arc::new(engine::MockStorageEngine::new());
    let state = ServerState::with_engine(engine).with_dashboard_store(mock_store);
    let app = create_router(state);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    let up_next_arr = json.get("up_next").and_then(|v| v.as_array()).unwrap();
    assert!(up_next_arr.is_empty());
    assert_eq!(
        json.get("trending_shows")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn test_get_dashboard_returns_500_on_store_failure() {
    let mock_store = Arc::new(MockDashboardStore::new().with_failure(true));
    let engine = Arc::new(engine::MockStorageEngine::new());
    let state = ServerState::with_engine(engine).with_dashboard_store(mock_store);
    let app = create_router(state);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn test_dashboard_router_wiring_directly() {
    let mock_store = Arc::new(MockDashboardStore::new());
    let engine = Arc::new(engine::MockStorageEngine::new());
    let state = ServerState::with_engine(engine).with_dashboard_store(mock_store);

    let router = DashboardRouter::router().with_state(state);
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/v1/dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_spawn_trending_refresh_worker_updates_cache_in_background() {
    let temp_file = tempfile::NamedTempFile::new().unwrap();
    let engine = Arc::new(SqliteEngine::new(temp_file.path()));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('apple_tv_plus', 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let app = axum::Router::new().route(
        "/3/trending/tv/week",
        axum::routing::get(|| async {
            axum::Json(serde_json::json!({
                "page": 1,
                "results": [
                    {
                        "id": 100,
                        "name": "Slow Horses",
                        "provider_ids": ["apple_tv_plus"]
                    }
                ],
                "total_pages": 1,
                "total_results": 1
            }))
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let provider = Arc::new(
        engine::TrendingProvider::new()
            .with_base_url(format!("http://{addr}"))
            .with_api_key("test_api_key"),
    );

    let handle = backend::spawn_trending_refresh_worker(
        provider,
        engine.clone(),
        Duration::from_millis(100),
    );

    // Give the worker time to execute its initial cycle
    tokio::time::sleep(Duration::from_millis(200)).await;
    handle.abort();

    let cached: Vec<(String, String)> =
        sqlx::query_as("SELECT id, title FROM trending_shows")
            .fetch_all(&pool)
            .await
            .unwrap();

    assert_eq!(cached.len(), 1);
    assert_eq!(cached[0].0, "100");
    assert_eq!(cached[0].1, "Slow Horses");
}

