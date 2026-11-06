use axum::routing::get;
use axum::{Json, Router};
use engine::tmdb::TrendingProvider;
use serde_json::json;
use tokio::net::TcpListener;

mod when_fetching_weekly_trending {
    use super::*;

    mod given_valid_tmdb_response {
        use super::*;

        #[tokio::test]
        async fn should_normalize_fields() {
            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|| async {
                    Json(json!({
                        "page": 1,
                        "results": [
                            {
                                "id": 100,
                                "name": "Slow Horses",
                                "overview": "British espionage drama.",
                                "poster_path": "/slow_horses.jpg",
                                "backdrop_path": "/slow_horses_bg.jpg",
                                "popularity": 85.5
                            }
                        ],
                        "total_pages": 1,
                        "total_results": 1
                    }))
                }),
            );

            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let provider = TrendingProvider::new()
                .with_base_url(format!("http://{addr}"))
                .with_api_key("test_api_key");

            let shows = provider
                .fetch_weekly_trending("test_api_key")
                .await
                .unwrap();
            assert_eq!(shows.len(), 1);
            assert_eq!(shows[0].id, "100");
            assert_eq!(shows[0].title, "Slow Horses");
            assert_eq!(
                shows[0].overview.as_deref(),
                Some("British espionage drama.")
            );
            assert_eq!(shows[0].popularity, Some(85.5));
            assert_eq!(
                shows[0].poster_url.as_deref(),
                Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg")
            );
            assert_eq!(
                shows[0].backdrop_url.as_deref(),
                Some("https://image.tmdb.org/t/p/w1280/slow_horses_bg.jpg")
            );
        }
    }
}

mod when_refreshing_trending_cache {
    use super::*;

    mod given_enabled_providers {
        use super::*;

        #[tokio::test]
        async fn should_filter_to_enabled_providers_and_persist() {
            let temp_file = tempfile::NamedTempFile::new().unwrap();
            let engine = engine::sqlite::SqliteEngine::new(temp_file.path());
            engine::traits::StorageEngine::initialize(&engine)
                .await
                .unwrap();
            let pool = engine.pool().await.unwrap();

            // Seed enabled subscriptions
            sqlx::query(
                r#"
                INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled)
                VALUES ('apple_tv_plus', 1), ('netflix_uk', 0)
                "#,
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|| async {
                    Json(json!({
                        "page": 1,
                        "results": [
                            {
                                "id": 100,
                                "name": "Slow Horses",
                                "overview": "Apple TV show",
                                "poster_path": "/sh.jpg",
                                "backdrop_path": "/sh_bg.jpg",
                                "popularity": 99.0,
                                "provider_ids": ["apple_tv_plus"]
                            },
                            {
                                "id": 200,
                                "name": "Stranger Things",
                                "overview": "Netflix show",
                                "poster_path": "/st.jpg",
                                "backdrop_path": "/st_bg.jpg",
                                "popularity": 95.0,
                                "provider_ids": ["netflix_uk"]
                            }
                        ],
                        "total_pages": 1,
                        "total_results": 2
                    }))
                }),
            );

            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let provider = TrendingProvider::new()
                .with_base_url(format!("http://{addr}"))
                .with_api_key("test_api_key");

            let count = provider
                .refresh_trending_cache(&pool, "test_api_key")
                .await
                .unwrap();
            assert_eq!(count, 1, "Only Slow Horses matches enabled providers");

            let cached: Vec<(String, String, i64)> =
                sqlx::query_as("SELECT id, title, rank FROM trending_shows ORDER BY rank ASC")
                    .fetch_all(&pool)
                    .await
                    .unwrap();

            assert_eq!(cached.len(), 1);
            assert_eq!(cached[0].0, "100");
            assert_eq!(cached[0].1, "Slow Horses");
        }
    }

    mod given_zero_enabled_providers {
        use super::*;

        #[tokio::test]
        async fn should_clear_cache() {
            let temp_file = tempfile::NamedTempFile::new().unwrap();
            let engine = engine::sqlite::SqliteEngine::new(temp_file.path());
            engine::traits::StorageEngine::initialize(&engine)
                .await
                .unwrap();
            let pool = engine.pool().await.unwrap();

            // Disable all subscriptions
            sqlx::query("INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('apple_tv_plus', 0)")
                .execute(&pool)
                .await
                .unwrap();

            // Pre-populate trending_shows
            sqlx::query(
                "INSERT INTO trending_shows (id, title, rank) VALUES ('old-1', 'Old Show', 1)",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|| async {
                    Json(json!({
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

            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let provider = TrendingProvider::new()
                .with_base_url(format!("http://{addr}"))
                .with_api_key("test_api_key");

            let count = provider
                .refresh_trending_cache(&pool, "test_api_key")
                .await
                .unwrap();
            assert_eq!(count, 0);

            let cached: Vec<(String,)> = sqlx::query_as("SELECT id FROM trending_shows")
                .fetch_all(&pool)
                .await
                .unwrap();
            assert!(
                cached.is_empty(),
                "trending_shows must be cleared when no providers enabled"
            );
        }
    }

    mod given_shows_in_database {
        use super::*;

        #[tokio::test]
        async fn should_resolve_providers_from_shows_and_show_providers() {
            let temp_file = tempfile::NamedTempFile::new().unwrap();
            let engine = engine::sqlite::SqliteEngine::new(temp_file.path());
            engine::traits::StorageEngine::initialize(&engine)
                .await
                .unwrap();
            let pool = engine.pool().await.unwrap();

            sqlx::query(
                "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('apple_tv_plus', 1), ('sky_tv', 1)"
            )
            .execute(&pool)
            .await
            .unwrap();

            // Show 100 has provider_ids in shows table
            sqlx::query(
                "INSERT INTO shows (id, title, provider_ids) VALUES ('100', 'Slow Horses', '[\"apple_tv_plus\"]')"
            )
            .execute(&pool)
            .await
            .unwrap();

            // Show 300 in shows and has entry in show_providers table
            sqlx::query("INSERT INTO shows (id, title) VALUES ('300', 'Gangs of London')")
                .execute(&pool)
                .await
                .unwrap();

            sqlx::query(
                "INSERT INTO show_providers (show_id, provider_id, region) VALUES ('300', 'sky_tv', 'GB')",
            )
            .execute(&pool)
            .await
            .unwrap();

            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|| async {
                    Json(json!({
                        "page": 1,
                        "results": [
                            {
                                "id": 100,
                                "name": "Slow Horses"
                            },
                            {
                                "id": 300,
                                "name": "Gangs of London"
                            },
                            {
                                "id": 400,
                                "name": "Unknown Nowhere Show"
                            }
                        ],
                        "total_pages": 1,
                        "total_results": 3
                    }))
                }),
            );

            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let provider = TrendingProvider::new()
                .with_base_url(format!("http://{addr}"))
                .with_api_key("test_api_key");

            let count = provider
                .refresh_trending_cache(&pool, "test_api_key")
                .await
                .unwrap();
            assert_eq!(count, 2);

            let cached: Vec<(String, String)> =
                sqlx::query_as("SELECT id, title FROM trending_shows ORDER BY rank ASC")
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            assert_eq!(cached.len(), 2);
            assert_eq!(cached[0].0, "100");
            assert_eq!(cached[1].0, "300");
        }
    }
}
