use axum::body::Body;
use axum::http::{Request, StatusCode};
use backend::{create_router, ServerState};
use engine::sqlite::SqliteEngine;
use engine::traits::{ScheduleStore, StorageEngine, SubscriptionStore};
use http_body_util::BodyExt;
use shared::models::ScheduleItem;
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn test_get_schedule_returns_filtered_and_ordered_drops() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_schedule_routes.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    let items = vec![
        ScheduleItem {
            id: "sched_1".into(),
            show_title: "Doctor Who".into(),
            episode_title: "Space Babies".into(),
            season_number: 14,
            episode_number: 1,
            air_date: "2024-05-11".into(),
            air_time: "19:00".into(),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            is_free_to_air: true,
            deep_link: Some("https://www.bbc.co.uk/iplayer/episodes/b006q2x0".into()),
            poster_url: Some("https://static.tvmaze.com/doctor_who.jpg".into()),
        },
        ScheduleItem {
            id: "sched_2".into(),
            show_title: "Stranger Things".into(),
            episode_title: "Chapter One".into(),
            season_number: 5,
            episode_number: 1,
            air_date: "2024-05-12".into(),
            air_time: "08:00".into(),
            provider_id: "netflix_uk".into(),
            provider_name: "Netflix UK".into(),
            is_free_to_air: false,
            deep_link: Some("https://www.netflix.com/title/stranger_things".into()),
            poster_url: Some("https://static.tvmaze.com/stranger_things.jpg".into()),
        },
    ];

    sqlite_engine.insert_schedule_items(&items).await.unwrap();

    // Disable netflix_uk
    let enabled_providers = vec!["bbc_iplayer".to_string()];
    sqlite_engine
        .update_subscriptions(&enabled_providers)
        .await
        .unwrap();

    let state = ServerState::new(
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        Arc::new(engine::MockConfigStore::new()),
        Arc::new(engine::MockTmdbValidator::new(true)),
        Arc::new(engine::MockScheduleProvider::new()),
    );

    let app = create_router(state);

    let request = Request::builder()
        .uri("/api/v1/schedule")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body = response.into_body().collect().await.unwrap().to_bytes();
    let schedule: Vec<ScheduleItem> = serde_json::from_slice(&body).unwrap();

    // Should only contain BBC Doctor Who, with Netflix excluded
    assert_eq!(schedule.len(), 1);
    assert_eq!(schedule[0].provider_id, "bbc_iplayer");
    assert_eq!(schedule[0].show_title, "Doctor Who");
    assert!(schedule[0].is_free_to_air);
    assert_eq!(
        schedule[0].deep_link.as_deref(),
        Some("https://www.bbc.co.uk/iplayer/episodes/b006q2x0")
    );
}

#[tokio::test]
async fn test_get_schedule_auto_syncs_from_provider_when_store_is_empty() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_auto_sync.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    let items = vec![ScheduleItem {
        id: "tvmaze_101".into(),
        show_title: "Sherlock".into(),
        episode_title: "A Study in Pink".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-05-11".into(),
        air_time: "20:00".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: Some("https://www.bbc.co.uk/iplayer/sherlock".into()),
        poster_url: None,
    }];

    let mock_provider = Arc::new(engine::MockScheduleProvider::with_items(items));

    let state = ServerState::new(
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        Arc::new(engine::MockConfigStore::new()),
        Arc::new(engine::MockTmdbValidator::new(true)),
        mock_provider,
    );

    let app = create_router(state);

    let request = Request::builder()
        .uri("/api/v1/schedule")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body = response.into_body().collect().await.unwrap().to_bytes();
    let schedule: Vec<ScheduleItem> = serde_json::from_slice(&body).unwrap();

    assert_eq!(schedule.len(), 1);
    assert_eq!(schedule[0].show_title, "Sherlock");
    assert_eq!(schedule[0].provider_id, "bbc_iplayer");
}

#[tokio::test]
async fn test_post_sync_schedule_populates_store_and_returns_ok() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_post_sync.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    let items = vec![ScheduleItem {
        id: "tvmaze_202".into(),
        show_title: "Luther".into(),
        episode_title: "Episode 1".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-05-12".into(),
        air_time: "21:00".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: None,
        poster_url: None,
    }];

    let mock_provider = Arc::new(engine::MockScheduleProvider::with_items(items));

    let state = ServerState::new(
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        sqlite_engine.clone(),
        Arc::new(engine::MockConfigStore::new()),
        Arc::new(engine::MockTmdbValidator::new(true)),
        mock_provider,
    );

    let app = create_router(state);

    let request = Request::builder()
        .uri("/api/v1/schedule/sync")
        .method("POST")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // Verify stored items in sqlite engine directly
    let stored = sqlite_engine.get_filtered_schedule().await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].show_title, "Luther");
}
