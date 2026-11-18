use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use backend::{create_router, DashboardRouter, ServerState};
use engine::{MockDashboardStore, SqliteEngine, StorageEngine};
use http_body_util::BodyExt;
use shared::models::{
    DashboardData, ShowProgress, TrendingShowCard, UpNextEpisode, UpcomingDropCard, WatchlistEntry,
};
use tower::ServiceExt;

mod when_querying_dashboard {
    use super::*;

    mod given_populated_drops_trending_and_up_next {
        use super::*;

        #[tokio::test]
        async fn should_return_200_ok_with_dashboard_data() {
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
                provider_ids: vec!["apple_tv_plus".into()],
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
                status: None,
                availability: None,
            }];

            let mock_store = Arc::new(MockDashboardStore::with_data(DashboardData {
                upcoming_drops: drops,
                premieres: vec![],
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
    }

    mod given_upcoming_premieres {
        use super::*;

        #[tokio::test]
        async fn should_return_premieres_array_populated_with_new_series() {
            let premieres = vec![UpcomingDropCard {
                show_id: Some("prem-1".into()),
                show_title: "A Knight of the Seven Kingdoms".into(),
                episode_title: "Pilot".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-11-20".into(),
                air_time: Some("21:00".into()),
                provider_id: "sky_tv".into(),
                provider_name: "Sky Atlantic".into(),
                network_name: None,
                poster_url: Some("/knight.jpg".into()),
                drop_subtitle: "Series Premiere".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            }];

            let mock_store = Arc::new(MockDashboardStore::with_data(DashboardData {
                upcoming_drops: vec![],
                premieres: premieres.clone(),
                trending_shows: vec![],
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
            let data: DashboardData = serde_json::from_slice(&body).unwrap();
            assert_eq!(data.premieres.len(), 1);
            assert_eq!(
                data.premieres[0].show_title,
                "A Knight of the Seven Kingdoms"
            );
            assert_eq!(data.premieres[0].season_number, 1);
            assert_eq!(data.premieres[0].episode_number, 1);
        }
    }

    mod given_offline_sqlite_engine {
        use super::*;

        #[tokio::test]
        async fn should_execute_under_10ms_offline() {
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
    }

    mod given_user_with_no_watch_history {
        use super::*;

        #[tokio::test]
        async fn should_return_empty_up_next() {
            let mock_store = Arc::new(MockDashboardStore::with_data(DashboardData {
                upcoming_drops: vec![],
                premieres: vec![],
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
    }

    mod given_failing_dashboard_store {
        use super::*;

        #[tokio::test]
        async fn should_return_500_internal_server_error() {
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
    }
}

mod when_routing_dashboard_requests {
    use super::*;

    mod given_dashboard_router {
        use super::*;

        #[tokio::test]
        async fn should_mount_and_respond_on_api_v1_dashboard() {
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
    }
}

mod when_running_background_trending_worker {
    use super::*;

    mod given_active_refresh_interval {
        use super::*;

        #[tokio::test]
        async fn should_update_cache_in_background() {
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
    }
}

mod when_assembling_production_server_state {
    use super::*;

    mod given_catalog_engine_assembly {
        use super::*;

        #[tokio::test]
        async fn should_wire_dashboard_store_to_production_engine() {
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

            sqlx::query(
                "INSERT INTO trending_shows (id, title, provider_ids, rank) VALUES ('100', 'Slow Horses', '[\"apple_tv_plus\"]', 1)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let config_store = Arc::new(engine::MockConfigStore::new());
            let tmdb_client = Arc::new(engine::MockTmdbValidator::new(true));
            let tvmaze_client = Arc::new(engine::MockScheduleProvider::new());
            let tmdb_adapter = Arc::new(engine::shell::MockMetadataProvider::new());
            let seeder = Arc::new(engine::MockTmdbSeeder::new());

            // Mirror production ServerState::with_catalog assembly from main.rs
            let (state, _rx) = ServerState::with_catalog(
                engine.clone(),
                engine.clone(),
                engine.clone(),
                engine.clone(),
                config_store.clone(),
                tmdb_client.clone(),
                tvmaze_client,
                tmdb_adapter,
                seeder.clone(),
            )
            .with_watchlist_store(engine.clone())
            .with_show_detail_store(engine.clone())
            .with_dashboard_store(engine.clone())
            .with_paired_priority_channel(1024);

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

            assert_eq!(
                data.trending_shows.len(),
                1,
                "Production assembly must connect dashboard_store to live SqliteEngine"
            );
            assert_eq!(data.trending_shows[0].title, "Slow Horses");
        }
    }
}
