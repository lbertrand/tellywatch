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

    mod given_bearer_token {
        use super::*;

        #[tokio::test]
        async fn should_authenticate_with_bearer_authorization_header() {
            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|headers: axum::http::HeaderMap| async move {
                    let auth = headers
                        .get(axum::http::header::AUTHORIZATION)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default();
                    if auth == "Bearer eyJ_valid_jwt_token" {
                        axum::response::Response::builder()
                            .status(axum::http::StatusCode::OK)
                            .header(axum::http::header::CONTENT_TYPE, "application/json")
                            .body(axum::body::Body::from(
                                json!({
                                    "page": 1,
                                    "results": [
                                        {
                                            "id": "slow-horses",
                                            "name": "Slow Horses"
                                        }
                                    ],
                                    "total_pages": 1,
                                    "total_results": 1
                                })
                                .to_string(),
                            ))
                            .unwrap()
                    } else {
                        axum::response::Response::builder()
                            .status(axum::http::StatusCode::UNAUTHORIZED)
                            .body(axum::body::Body::empty())
                            .unwrap()
                    }
                }),
            );

            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let provider = TrendingProvider::new().with_base_url(format!("http://{addr}"));
            let shows = provider
                .fetch_weekly_trending("  eyJ_valid_jwt_token  ")
                .await
                .unwrap();
            assert_eq!(shows.len(), 1);
            assert_eq!(shows[0].id, "slow-horses");
            assert_eq!(shows[0].title, "Slow Horses");
        }
    }

    mod given_http_error_response {
        use super::*;

        #[tokio::test]
        async fn should_return_connection_failed_on_error_status() {
            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|| async {
                    axum::response::Response::builder()
                        .status(axum::http::StatusCode::INTERNAL_SERVER_ERROR)
                        .body(axum::body::Body::from("Internal Server Error"))
                        .unwrap()
                }),
            );

            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let provider = TrendingProvider::new().with_base_url(format!("http://{addr}"));
            let error = provider
                .fetch_weekly_trending("test_api_key")
                .await
                .unwrap_err();

            match error {
                shared::models::EngineError::ConnectionFailed(message) => {
                    assert!(message.contains("500"));
                }
                other => panic!("Expected ConnectionFailed error, got: {other:?}"),
            }
        }
    }

    mod given_invalid_json_response {
        use super::*;

        #[tokio::test]
        async fn should_return_connection_failed_on_malformed_json() {
            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|| async {
                    axum::response::Response::builder()
                        .status(axum::http::StatusCode::OK)
                        .header(axum::http::header::CONTENT_TYPE, "application/json")
                        .body(axum::body::Body::from("<html>Not JSON</html>"))
                        .unwrap()
                }),
            );

            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });

            let provider = TrendingProvider::new().with_base_url(format!("http://{addr}"));
            let error = provider
                .fetch_weekly_trending("test_api_key")
                .await
                .unwrap_err();

            match error {
                shared::models::EngineError::ConnectionFailed(message) => {
                    assert!(message.contains("Failed to parse TMDB trending response"));
                }
                other => panic!("Expected ConnectionFailed error, got: {other:?}"),
            }
        }
    }

    mod given_network_connection_failure {
        use super::*;

        #[tokio::test]
        async fn should_return_connection_failed_when_unreachable() {
            let provider = TrendingProvider::new().with_base_url("http://127.0.0.1:1");
            let error = provider
                .fetch_weekly_trending("test_api_key")
                .await
                .unwrap_err();

            match error {
                shared::models::EngineError::ConnectionFailed(message) => {
                    assert!(message.contains("Failed to query TMDB trending"));
                }
                other => panic!("Expected ConnectionFailed error, got: {other:?}"),
            }
        }
    }

    mod given_various_field_types_and_url_formats {
        use super::*;

        #[tokio::test]
        async fn should_parse_ids_and_preserve_full_urls() {
            let app = Router::new().route(
                "/3/trending/tv/week",
                get(|| async {
                    Json(json!({
                        "page": 1,
                        "results": [
                            {
                                "id": 555,
                                "name": "Show One",
                                "poster_path": "https://images.example.com/poster.jpg",
                                "backdrop_path": "http://images.example.com/backdrop.jpg"
                            },
                            {
                                "id": "show-two",
                                "name": null,
                                "poster_path": null,
                                "backdrop_path": null
                            },
                            {
                                "id": true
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

            let provider = TrendingProvider::new().with_base_url(format!("http://{addr}"));
            let shows = provider
                .fetch_weekly_trending("test_api_key")
                .await
                .unwrap();

            assert_eq!(shows.len(), 3);
            assert_eq!(shows[0].id, "555");
            assert_eq!(
                shows[0].poster_url.as_deref(),
                Some("https://images.example.com/poster.jpg")
            );
            assert_eq!(
                shows[0].backdrop_url.as_deref(),
                Some("http://images.example.com/backdrop.jpg")
            );

            assert_eq!(shows[1].id, "show-two");
            assert_eq!(shows[1].title, "Unknown");
            assert_eq!(shows[1].poster_url, None);
            assert_eq!(shows[1].backdrop_url, None);

            assert_eq!(shows[2].id, "true");
        }
    }
}

mod when_resolving_api_key {
    use super::*;
    use std::sync::Arc;

    mod given_explicit_api_key {
        use super::*;

        #[tokio::test]
        async fn should_resolve_trimmed_inline_key() {
            let provider = TrendingProvider::new().with_api_key("   custom_key_123   ");
            let resolved = provider.resolve_api_key().await;
            assert_eq!(resolved.as_deref(), Some("custom_key_123"));
        }
    }

    mod given_config_store {
        use super::*;

        #[tokio::test]
        async fn should_resolve_from_config_store_when_inline_absent() {
            let config_store = Arc::new(engine::MockConfigStore::with_key("config_key_456"));
            let provider = TrendingProvider::new().with_config_store(config_store);
            let resolved = provider.resolve_api_key().await;
            assert_eq!(resolved.as_deref(), Some("config_key_456"));
        }
    }

    mod given_empty_configuration {
        use super::*;

        #[tokio::test]
        async fn should_return_none_when_no_key_configured() {
            let provider = TrendingProvider::new().with_api_key("   ");
            assert_eq!(provider.resolve_api_key().await, None);

            let empty_store = Arc::new(engine::MockConfigStore::new());
            let provider_empty_store = TrendingProvider::new().with_config_store(empty_store);
            assert_eq!(provider_empty_store.resolve_api_key().await, None);

            let default_provider = TrendingProvider::default();
            assert_eq!(default_provider.resolve_api_key().await, None);
        }
    }
}

mod when_instantiating_provider {
    use super::*;

    mod given_default_and_debug_implementations {
        use super::*;

        #[tokio::test]
        async fn should_support_builder_methods_and_debug_formatting() {
            let client = reqwest::Client::new();
            let config_store = std::sync::Arc::new(engine::MockConfigStore::new());
            let provider = TrendingProvider::new()
                .with_base_url("https://api.tmdb.org")
                .with_api_key("key")
                .with_client(client)
                .with_config_store(config_store);

            let debug_string = format!("{provider:?}");
            assert!(debug_string.contains("TrendingProvider"));
            assert!(debug_string.contains("base_url"));
            assert!(debug_string.contains("has_api_key: true"));
            assert!(debug_string.contains("has_config_store: true"));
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

    mod given_trending_show_without_local_provider_data {
        use super::*;

        #[tokio::test]
        async fn should_query_tmdb_watch_providers_and_populate_trending_cache() {
            let temp_file = tempfile::NamedTempFile::new().unwrap();
            let engine = engine::sqlite::SqliteEngine::new(temp_file.path());
            engine::traits::StorageEngine::initialize(&engine)
                .await
                .unwrap();
            let pool = engine.pool().await.unwrap();

            // Enable apple_tv_plus subscription
            sqlx::query(
                "INSERT OR REPLACE INTO user_subscriptions (provider_id, is_enabled) VALUES ('apple_tv_plus', 1)"
            )
            .execute(&pool)
            .await
            .unwrap();

            // Mock TMDB router with both trending endpoint and /3/tv/:id/watch/providers
            let app = Router::new()
                .route(
                    "/3/trending/tv/week",
                    get(|| async {
                        Json(json!({
                            "page": 1,
                            "results": [
                                {
                                    "id": 999,
                                    "name": "Severance",
                                    "overview": "Office mystery.",
                                    "poster_path": "/sev.jpg",
                                    "backdrop_path": "/sev_bg.jpg",
                                    "popularity": 88.0
                                    // Notice: no provider_ids in the response!
                                }
                            ],
                            "total_pages": 1,
                            "total_results": 1
                        }))
                    }),
                )
                .route(
                    "/3/tv/999/watch/providers",
                    get(|| async {
                        Json(json!({
                            "id": 999,
                            "results": {
                                "GB": {
                                    "link": "https://www.themoviedb.org/tv/999/watch?locale=GB",
                                    "flatrate": [
                                        {
                                            "provider_id": 350,
                                            "provider_name": "Apple TV Plus"
                                        }
                                    ]
                                }
                            }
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

            assert_eq!(
                count, 1,
                "Severance should resolve apple_tv_plus via TMDB watch providers and be cached"
            );

            let cached: Vec<(String, String, String)> =
                sqlx::query_as("SELECT id, title, provider_ids FROM trending_shows")
                    .fetch_all(&pool)
                    .await
                    .unwrap();

            assert_eq!(cached.len(), 1);
            assert_eq!(cached[0].0, "999");
            assert_eq!(cached[0].1, "Severance");
            assert!(cached[0].2.contains("apple_tv_plus"));
        }
    }
}
