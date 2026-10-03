use axum::body::Body;
use axum::http::{Request, StatusCode};
use backend::{create_router, ServerState};
use engine::sqlite::SqliteEngine;
use engine::traits::{ScheduleStore, StorageEngine, SubscriptionStore};
use http_body_util::BodyExt;
use shared::models::ScheduleItem;
use std::sync::Arc;
use tower::ServiceExt;

mod when_querying_schedule_with_stored_listings {
    use super::*;

    mod given_subscriptions_and_stored_drops {
        use super::*;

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
                    description: None,
                    network_name: None,
                    show_id: None,
                },
                ScheduleItem {
                    id: "sched_2".into(),
                    show_title: "Stranger Things".into(),
                    episode_title: "Chapter One".into(),
                    season_number: 5,
                    episode_number: 1,
                    air_date: "2024-05-12".into(),
                    air_time: "08:00".into(),
                    provider_id: "itvx".into(),
                    provider_name: "ITVX".into(),
                    is_free_to_air: true,
                    deep_link: Some("https://www.itv.com/watch/stranger_things".into()),
                    poster_url: Some("https://static.tvmaze.com/stranger_things.jpg".into()),
                    description: None,
                    network_name: None,
                    show_id: None,
                },
            ];

            sqlite_engine.insert_schedule_items(&items).await.unwrap();

            // Disable itvx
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
                Arc::new(engine::shell::MockMetadataProvider::new()),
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
    }

    mod given_empty_store {
        use super::*;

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
                description: None,
                network_name: None,
                show_id: None,
            }];

            let mock_provider = Arc::new(engine::MockScheduleProvider::with_items(items));

            let state = ServerState::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                Arc::new(engine::MockConfigStore::new()),
                Arc::new(engine::MockTmdbValidator::new(true)),
                mock_provider,
                Arc::new(engine::shell::MockMetadataProvider::new()),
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
    }
}

mod when_syncing_schedule {
    use super::*;

    mod given_valid_provider_listings {
        use super::*;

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
                description: None,
                network_name: None,
                show_id: None,
            }];

            let mock_provider = Arc::new(engine::MockScheduleProvider::with_items(items));

            let state = ServerState::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                Arc::new(engine::MockConfigStore::new()),
                Arc::new(engine::MockTmdbValidator::new(true)),
                mock_provider,
                Arc::new(engine::shell::MockMetadataProvider::new()),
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
    }
}

mod when_querying_schedule_concurrently {
    use super::*;

    mod given_concurrent_providers {
        use super::*;

        #[tokio::test]
        async fn test_get_schedule_concurrent_tvmaze_and_tmdb_concatenates_drops() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_concurrent_schedule.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let tvmaze_items = vec![ScheduleItem {
                id: "tvmaze_1".into(),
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
                description: None,
                network_name: None,
                show_id: None,
            }];
            sqlite_engine
                .insert_schedule_items(&tvmaze_items)
                .await
                .unwrap();

            let enabled_providers = vec!["bbc_iplayer".to_string(), "itvx".to_string()];
            sqlite_engine
                .update_subscriptions(&enabled_providers)
                .await
                .unwrap();

            let tmdb_items = vec![ScheduleItem {
                id: "tmdb_94997".into(),
                show_title: "Slow Horses".into(),
                episode_title: "Streaming Drop".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2024-05-13".into(),
                air_time: "00:00".into(),
                provider_id: "itvx".into(),
                provider_name: "ITVX".into(),
                is_free_to_air: true,
                deep_link: Some("https://www.themoviedb.org/tv/94997".into()),
                poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".into()),
                description: None,
                network_name: None,
                show_id: None,
            }];
            let tmdb_provider =
                Arc::new(engine::shell::MockMetadataProvider::with_items(tmdb_items));

            let config_store = Arc::new(engine::MockConfigStore::with_key("valid_tmdb_key"));

            let state = ServerState::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                config_store,
                Arc::new(engine::MockTmdbValidator::new(true)),
                Arc::new(engine::MockScheduleProvider::new()),
                tmdb_provider,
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

            assert_eq!(schedule.len(), 2);
            assert!(schedule
                .iter()
                .any(|item| item.provider_id == "bbc_iplayer" && item.show_title == "Doctor Who"));
            assert!(schedule
                .iter()
                .any(|item| item.provider_id == "itvx" && item.show_title == "Slow Horses"));
        }
    }

    mod given_tmdb_rate_limiting {
        use super::*;

        #[tokio::test]
        async fn test_get_schedule_tmdb_429_degrades_gracefully_to_tvmaze_only() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_tmdb_429.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let tvmaze_items = vec![ScheduleItem {
                id: "tvmaze_1".into(),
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
                description: None,
                network_name: None,
                show_id: None,
            }];
            sqlite_engine
                .insert_schedule_items(&tvmaze_items)
                .await
                .unwrap();

            let tmdb_provider = Arc::new(engine::shell::MockMetadataProvider::with_error(
                shared::models::EngineError::ConnectionFailed(
                    "TMDB API rate limited (HTTP 429)".into(),
                ),
            ));
            let config_store = Arc::new(engine::MockConfigStore::with_key("valid_tmdb_key"));

            let state = ServerState::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                config_store,
                Arc::new(engine::MockTmdbValidator::new(true)),
                Arc::new(engine::MockScheduleProvider::new()),
                tmdb_provider,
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
            assert_eq!(schedule[0].show_title, "Doctor Who");
            assert_eq!(schedule[0].provider_id, "bbc_iplayer");
        }
    }
}

mod when_querying_schedule_with_tmdb_key_configuration {
    use super::*;

    mod given_missing_tmdb_key {
        use super::*;

        #[tokio::test]
        async fn test_get_schedule_missing_tmdb_key_returns_tvmaze_only() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_missing_key.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let tvmaze_items = vec![ScheduleItem {
                id: "tvmaze_1".into(),
                show_title: "Doctor Who".into(),
                episode_title: "Space Babies".into(),
                season_number: 14,
                episode_number: 1,
                air_date: "2024-05-11".into(),
                air_time: "19:00".into(),
                provider_id: "bbc_iplayer".into(),
                provider_name: "BBC iPlayer".into(),
                is_free_to_air: true,
                deep_link: None,
                poster_url: None,
                description: None,
                network_name: None,
                show_id: None,
            }];
            sqlite_engine
                .insert_schedule_items(&tvmaze_items)
                .await
                .unwrap();

            let tmdb_items = vec![ScheduleItem {
                id: "tmdb_94997".into(),
                show_title: "Slow Horses".into(),
                episode_title: "Streaming Drop".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2024-05-13".into(),
                air_time: "00:00".into(),
                provider_id: "apple_tv_plus".into(),
                provider_name: "Apple TV+".into(),
                is_free_to_air: false,
                deep_link: None,
                poster_url: None,
                description: None,
                network_name: None,
                show_id: None,
            }];
            let tmdb_provider =
                Arc::new(engine::shell::MockMetadataProvider::with_items(tmdb_items));
            let config_store = Arc::new(engine::MockConfigStore::new()); // No key

            let state = ServerState::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                config_store,
                Arc::new(engine::MockTmdbValidator::new(true)),
                Arc::new(engine::MockScheduleProvider::new()),
                tmdb_provider,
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
            assert_eq!(schedule[0].show_title, "Doctor Who");
        }
    }

    mod given_whitespace_tmdb_key {
        use super::*;

        #[tokio::test]
        async fn test_get_schedule_whitespace_tmdb_key_returns_tvmaze_only() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_whitespace_key.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let tvmaze_items = vec![ScheduleItem {
                id: "tvmaze_1".into(),
                show_title: "Doctor Who".into(),
                episode_title: "Space Babies".into(),
                season_number: 14,
                episode_number: 1,
                air_date: "2024-05-11".into(),
                air_time: "19:00".into(),
                provider_id: "bbc_iplayer".into(),
                provider_name: "BBC iPlayer".into(),
                is_free_to_air: true,
                deep_link: None,
                poster_url: None,
                description: None,
                network_name: None,
                show_id: None,
            }];
            sqlite_engine
                .insert_schedule_items(&tvmaze_items)
                .await
                .unwrap();

            let tmdb_items = vec![ScheduleItem {
                id: "tmdb_94997".into(),
                show_title: "Slow Horses".into(),
                episode_title: "Streaming Drop".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2024-05-13".into(),
                air_time: "00:00".into(),
                provider_id: "apple_tv_plus".into(),
                provider_name: "Apple TV+".into(),
                is_free_to_air: false,
                deep_link: None,
                poster_url: None,
                description: None,
                network_name: None,
                show_id: None,
            }];
            let tmdb_provider =
                Arc::new(engine::shell::MockMetadataProvider::with_items(tmdb_items));
            let config_store = Arc::new(engine::MockConfigStore::with_key("   ")); // Whitespace key

            let state = ServerState::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                config_store,
                Arc::new(engine::MockTmdbValidator::new(true)),
                Arc::new(engine::MockScheduleProvider::new()),
                tmdb_provider,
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
            assert_eq!(schedule[0].show_title, "Doctor Who");
        }
    }
}

mod when_querying_schedule_with_duplicate_drops {
    use super::*;

    mod given_duplicate_broadcast_and_streaming_drops {
        use super::*;

        #[tokio::test]
        async fn test_get_schedule_deduplicates_tvmaze_and_tmdb_favoring_tmdb_poster() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_dedup_schedule.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let tvmaze_items = vec![ScheduleItem {
                id: "tvmaze_1".into(),
                show_title: "Doctor Who".into(),
                episode_title: "Space Babies".into(),
                season_number: 14,
                episode_number: 1,
                air_date: "2024-05-11".into(),
                air_time: "20:00".into(),
                provider_id: "bbc_iplayer".into(),
                provider_name: "BBC iPlayer".into(),
                is_free_to_air: true,
                deep_link: Some("https://www.bbc.co.uk/iplayer/episodes/b006q2x0".into()),
                poster_url: Some("https://static.tvmaze.com/doctor_who_low.jpg".into()),
                description: Some("TVMaze synopsis".into()),
                network_name: None,
                show_id: None,
            }];
            sqlite_engine
                .insert_schedule_items(&tvmaze_items)
                .await
                .unwrap();

            let enabled_providers = vec!["bbc_iplayer".to_string(), "channel4".to_string()];
            sqlite_engine
                .update_subscriptions(&enabled_providers)
                .await
                .unwrap();

            let tmdb_items = vec![ScheduleItem {
                id: "tmdb_94997".into(),
                show_title: "Doctor Who".into(),
                episode_title: "Streaming Drop".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2024-05-11".into(),
                air_time: "00:00".into(),
                provider_id: "channel4".into(),
                provider_name: "Channel 4".into(),
                is_free_to_air: true,
                deep_link: Some("https://www.themoviedb.org/tv/94997".into()),
                poster_url: Some("https://image.tmdb.org/t/p/w500/doctor_who_high.jpg".into()),
                description: Some("TMDB overview".into()),
                network_name: None,
                show_id: None,
            }];
            let tmdb_provider =
                Arc::new(engine::shell::MockMetadataProvider::with_items(tmdb_items));
            let config_store = Arc::new(engine::MockConfigStore::with_key("valid_tmdb_key"));

            let state = ServerState::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                config_store,
                Arc::new(engine::MockTmdbValidator::new(true)),
                Arc::new(engine::MockScheduleProvider::new()),
                tmdb_provider,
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

            assert_eq!(
                schedule.len(),
                1,
                "Duplicate Doctor Who must be merged into 1 item"
            );
            assert_eq!(schedule[0].show_title, "Doctor Who");
            assert_eq!(
                schedule[0].air_time, "20:00",
                "Must retain TVMaze broadcast time"
            );
            assert_eq!(
                schedule[0].poster_url.as_deref(),
                Some("https://image.tmdb.org/t/p/w500/doctor_who_high.jpg"),
                "Must retain TMDB high-res poster"
            );
            assert_eq!(
                schedule[0].description.as_deref(),
                Some("TMDB overview"),
                "Must retain TMDB description"
            );
            assert_eq!(schedule[0].provider_id, "bbc_iplayer");
        }
    }
}
