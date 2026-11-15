use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use backend::{create_router, ServerState};
use engine::traits::{ShowDetailStore, WatchlistStore};
use engine::{MockWatchlistStore, SqliteEngine, StorageEngine};
use http_body_util::BodyExt;
use shared::models::{
    EpisodeRecord, RichShowDetail, SeasonSummary, ShowProgress, UpNextEpisode, WatchlistEntry,
};
use tower::ServiceExt;

/// Creates a test app instance backed by `MockWatchlistStore` pre-seeded with test data.
async fn setup_mock_app() -> (Router, Arc<MockWatchlistStore>) {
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
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-100".into(),
            season_number: 1,
            episode_number: 2,
            name: "Episode 2".into(),
            air_date: Some("2026-01-08".into()),
            overview: None,
            ..Default::default()
        },
    ];
    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 2,
        name: "Season 1".into(),
        ..Default::default()
    }];
    mock_watchlist
        .seed_seasons_and_episodes("show-100", &seasons, &episodes)
        .await;

    let engine = Arc::new(engine::MockStorageEngine::new());
    let state = ServerState::with_engine(engine).with_watchlist_store(mock_watchlist.clone());
    (create_router(state), mock_watchlist)
}

/// Creates a test app instance with an uninitialized SQLite store that always triggers errors.
fn setup_uninitialized_app() -> Router {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("uninit_watchlist_routes.db");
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
    .with_watchlist_store(uninit_engine);

    create_router(state)
}

mod when_querying_watchlist {
    use super::*;

    mod given_populated_watchlist {
        use super::*;

        #[tokio::test]
        async fn then_returns_all_entries_with_progress_metrics() {
            let (app, _) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/watchlist")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let entries: Vec<WatchlistEntry> = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].show_id, "show-100");
            assert_eq!(entries[0].progress.total_episodes, 2);
            assert_eq!(entries[0].progress.watched_episodes, 0);
            assert_eq!(entries[0].progress.percentage, 0.0);
        }
    }

    mod given_uninitialized_database {
        use super::*;

        #[tokio::test]
        async fn then_returns_internal_server_error() {
            let app = setup_uninitialized_app();

            let req = Request::builder()
                .uri("/api/v1/watchlist")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_adding_show_to_watchlist {
    use super::*;

    mod given_valid_show_id {
        use super::*;

        #[tokio::test]
        async fn then_adds_show_and_returns_ok() {
            let (app, store) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/watchlist/show-200")
                .method("POST")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            assert!(store.is_in_watchlist("show-200").await.unwrap());
        }
    }

    mod given_whitespace_or_empty_show_id {
        use super::*;

        #[tokio::test]
        async fn then_returns_bad_request() {
            let (app, _) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/watchlist/%20")
                .method("POST")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        }
    }

    mod given_uninitialized_database {
        use super::*;

        #[tokio::test]
        async fn then_returns_internal_server_error() {
            let app = setup_uninitialized_app();

            let req = Request::builder()
                .uri("/api/v1/watchlist/show-1")
                .method("POST")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_removing_show_from_watchlist {
    use super::*;

    mod given_valid_show_id {
        use super::*;

        #[tokio::test]
        async fn then_removes_show_and_returns_ok() {
            let (app, store) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/watchlist/show-100")
                .method("DELETE")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            assert!(!store.is_in_watchlist("show-100").await.unwrap());
        }
    }

    mod given_whitespace_or_empty_show_id {
        use super::*;

        #[tokio::test]
        async fn then_returns_bad_request() {
            let (app, _) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/watchlist/%20")
                .method("DELETE")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        }
    }

    mod given_uninitialized_database {
        use super::*;

        #[tokio::test]
        async fn then_returns_internal_server_error() {
            let app = setup_uninitialized_app();

            let req = Request::builder()
                .uri("/api/v1/watchlist/show-1")
                .method("DELETE")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_querying_show_progress {
    use super::*;

    mod given_show_with_episodes {
        use super::*;

        #[tokio::test]
        async fn then_returns_progress_calculated_by_up_next_engine() {
            let (app, _) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/shows/show-100/progress")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(progress.total_episodes, 2);
            assert_eq!(progress.watched_episodes, 0);
            assert_eq!(progress.percentage, 0.0);
            assert_eq!(
                progress.up_next,
                Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 1,
                    title: "Episode 1".into(),
                    air_date: Some("2026-01-01".into()),
                })
            );
        }
    }

    mod given_whitespace_show_id {
        use super::*;

        #[tokio::test]
        async fn then_returns_bad_request() {
            let (app, _) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/shows/%20/progress")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        }
    }

    mod given_uninitialized_database {
        use super::*;

        #[tokio::test]
        async fn then_returns_internal_server_error() {
            let app = setup_uninitialized_app();

            let req = Request::builder()
                .uri("/api/v1/shows/show-1/progress")
                .method("GET")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_toggling_episode_watch_state {
    use super::*;

    mod given_valid_payload {
        use super::*;

        #[tokio::test]
        async fn then_updates_watch_history_and_returns_updated_progress() {
            let (app, _) = setup_mock_app().await;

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(progress.total_episodes, 2);
            assert_eq!(progress.watched_episodes, 1);
            assert_eq!(progress.percentage, 50.0);
            assert!(!progress.is_completed);
            assert_eq!(
                progress.up_next,
                Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 2,
                    title: "Episode 2".into(),
                    air_date: Some("2026-01-08".into()),
                })
            );
        }
    }

    mod given_whitespace_show_id {
        use super::*;

        #[tokio::test]
        async fn then_returns_bad_request() {
            let (app, _) = setup_mock_app().await;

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        }
    }

    mod given_uninitialized_database {
        use super::*;

        #[tokio::test]
        async fn then_returns_internal_server_error() {
            let app = setup_uninitialized_app();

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_toggling_season_watch_state {
    use super::*;

    mod given_valid_payload {
        use super::*;

        #[tokio::test]
        async fn then_marks_all_episodes_watched_and_returns_complete_progress() {
            let (app, _) = setup_mock_app().await;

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(progress.total_episodes, 2);
            assert_eq!(progress.watched_episodes, 2);
            assert_eq!(progress.percentage, 100.0);
            assert!(progress.is_completed);
            assert_eq!(progress.up_next, None);
        }
    }

    mod given_whitespace_show_id {
        use super::*;

        #[tokio::test]
        async fn then_returns_bad_request() {
            let (app, _) = setup_mock_app().await;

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        }
    }

    mod given_uninitialized_database {
        use super::*;

        #[tokio::test]
        async fn then_returns_internal_server_error() {
            let app = setup_uninitialized_app();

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_resetting_watch_progress {
    use super::*;

    mod given_valid_payload {
        use super::*;

        #[tokio::test]
        async fn then_clears_history_and_returns_zero_progress() {
            let (app, store) = setup_mock_app().await;

            // First mark an episode watched
            store
                .set_episode_watched("show-100", 1, 1, true)
                .await
                .unwrap();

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let progress: ShowProgress = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(progress.watched_episodes, 0);
            assert_eq!(progress.percentage, 0.0);
            assert!(!progress.is_completed);
        }
    }

    mod given_whitespace_show_id {
        use super::*;

        #[tokio::test]
        async fn then_returns_bad_request() {
            let (app, _) = setup_mock_app().await;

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        }
    }

    mod given_uninitialized_database {
        use super::*;

        #[tokio::test]
        async fn then_returns_internal_server_error() {
            let app = setup_uninitialized_app();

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
            let res = app.oneshot(req).await.unwrap();

            assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_executing_e2e_with_sqlite_engine {
    use super::*;

    mod given_real_sqlite_database {
        use super::*;

        #[tokio::test]
        async fn then_verifies_full_watchlist_lifecycle_with_up_next_engine() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_watchlist_e2e.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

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
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-real-1".into(),
                    season_number: 1,
                    episode_number: 2,
                    name: "Real Ep 2".into(),
                    air_date: Some("2026-03-08".into()),
                    overview: None,
                    ..Default::default()
                },
            ];
            let seasons = vec![SeasonSummary {
                season_number: 1,
                episode_count: 2,
                name: "Season 1".into(),
                ..Default::default()
            }];
            sqlite_engine
                .upsert_rich_show_detail(
                    &RichShowDetail {
                        id: "show-real-1".into(),
                        title: "Real Show 1".into(),
                        ..Default::default()
                    },
                    &seasons,
                    &episodes,
                )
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

            // 1. Add to watchlist
            let req = Request::builder()
                .uri("/api/v1/watchlist/show-real-1")
                .method("POST")
                .body(Body::empty())
                .unwrap();
            let res = app.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);

            // 2. Query watchlist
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
            assert_eq!(entries[0].progress.total_episodes, 2);
            assert_eq!(entries[0].progress.watched_episodes, 0);

            // 3. Toggle episode 1 watched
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
    }

    mod when_querying_show_seasons {
        use super::*;
        use shared::models::SeasonDetail;

        #[tokio::test]
        async fn given_valid_show_id_then_returns_seasons_with_episodes_and_watch_state() {
            let (app, _) = setup_mock_app().await;

            let req = Request::builder()
                .uri("/api/v1/shows/show-100/seasons")
                .body(Body::empty())
                .unwrap();
            let res = app.oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);

            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let seasons: Vec<SeasonDetail> = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(seasons.len(), 1);
            assert_eq!(seasons[0].season_number, 1);
            assert_eq!(seasons[0].episodes.len(), 2);
            assert_eq!(seasons[0].episodes[0].name, "Episode 1");
            assert!(!seasons[0].episodes[0].watched);
        }
    }
}
