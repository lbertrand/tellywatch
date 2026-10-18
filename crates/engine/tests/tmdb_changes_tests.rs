use axum::extract::Query;
use axum::routing::get;
use axum::{Json, Router};
use engine::tmdb::changes::TmdbChangesClient;
use std::collections::HashMap;
use std::net::SocketAddr;

async fn spawn_mock_server(app: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), handle)
}

mod when_fetching_changed_show_ids {
    use super::*;

    mod given_24h_date_range_single_page {
        use super::*;

        #[tokio::test]
        async fn it_queries_tv_changes_with_start_and_end_date_and_returns_show_ids() {
            let app = Router::new().route(
                "/3/tv/changes",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    assert_eq!(
                        params.get("start_date").map(String::as_str),
                        Some("2026-10-17")
                    );
                    assert_eq!(
                        params.get("end_date").map(String::as_str),
                        Some("2026-10-18")
                    );
                    Json(serde_json::json!({
                        "results": [
                            { "id": 1399, "adult": false },
                            { "id": 66732, "adult": false }
                        ],
                        "page": 1,
                        "total_pages": 1,
                        "total_results": 2
                    }))
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let client = TmdbChangesClient::new().with_base_url(base_url);

            let ids = client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .expect("Expected single-page changes query to succeed");
            server.abort();

            assert_eq!(ids, vec!["1399".to_string(), "66732".to_string()]);
        }
    }

    mod given_multi_page_changes_response {
        use super::*;

        #[tokio::test]
        async fn it_traverses_all_pages_and_aggregates_unique_show_ids() {
            let requested_pages = std::sync::Arc::new(tokio::sync::Mutex::new(Vec::<u32>::new()));
            let pages_clone = requested_pages.clone();

            let app = Router::new().route(
                "/3/tv/changes",
                get(move |Query(params): Query<HashMap<String, String>>| {
                    let pages = pages_clone.clone();
                    async move {
                        assert_eq!(
                            params.get("start_date").map(String::as_str),
                            Some("2026-10-17")
                        );
                        assert_eq!(
                            params.get("end_date").map(String::as_str),
                            Some("2026-10-18")
                        );
                        let page = params
                            .get("page")
                            .and_then(|p| p.parse::<u32>().ok())
                            .unwrap_or(1);
                        pages.lock().await.push(page);

                        match page {
                            1 => Json(serde_json::json!({
                                "results": [
                                    { "id": 1001, "adult": false },
                                    { "id": "1002", "adult": false }
                                ],
                                "page": 1,
                                "total_pages": 3,
                                "total_results": 5
                            })),
                            2 => Json(serde_json::json!({
                                "results": [
                                    { "id": 1002, "adult": false },
                                    { "id": 1003, "adult": false }
                                ],
                                "page": 2,
                                "total_pages": 3,
                                "total_results": 5
                            })),
                            3 => Json(serde_json::json!({
                                "results": [
                                    { "id": 1004, "adult": false },
                                    { "id": "" },
                                    { "other": 123 }
                                ],
                                "page": 3,
                                "total_pages": 3,
                                "total_results": 5
                            })),
                            _ => panic!("Unexpected page request: {page}"),
                        }
                    }
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let client = TmdbChangesClient::new().with_base_url(base_url);

            let ids = client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .expect("Expected paginated changes query to succeed");
            server.abort();

            assert_eq!(
                ids,
                vec![
                    "1001".to_string(),
                    "1002".to_string(),
                    "1003".to_string(),
                    "1004".to_string()
                ]
            );
            assert_eq!(*requested_pages.lock().await, vec![1, 2, 3]);
        }
    }

    mod given_network_errors_and_rate_limits {
        use super::*;
        use axum::http::StatusCode;
        use axum::response::IntoResponse;
        use shared::models::EngineError;
        use std::time::Duration;

        #[tokio::test]
        async fn it_returns_engine_error_on_network_failure_and_redacts_api_key() {
            let secret_key = "super_secret_changes_key_999";
            let client = TmdbChangesClient::new()
                .with_base_url("http://127.0.0.1:1")
                .with_api_key(secret_key)
                .with_timeout(Duration::from_millis(200));

            let err = client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .expect_err("Expected network failure to return EngineError");

            match err {
                EngineError::ConnectionFailed(msg) => {
                    assert!(
                        !msg.contains(secret_key),
                        "Error message must not leak API key, got: {msg}"
                    );
                }
                other => panic!("Expected EngineError::ConnectionFailed, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn it_returns_engine_error_on_http_429_rate_limit() {
            let app = Router::new().route(
                "/3/tv/changes",
                get(|| async {
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        r#"{"status_code":25,"status_message":"Your request count is over the allowed limit."}"#,
                    )
                        .into_response()
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let client = TmdbChangesClient::new().with_base_url(base_url);

            let err = client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .expect_err("Expected HTTP 429 rate limit to return EngineError");
            server.abort();

            match err {
                EngineError::ConnectionFailed(msg) => {
                    assert!(
                        msg.contains("rate limited") && msg.contains("429"),
                        "Expected rate limit message, got: {msg}"
                    );
                }
                other => panic!("Expected EngineError::ConnectionFailed, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn it_returns_engine_error_on_unauthorized_and_server_errors_and_malformed_json() {
            let app_401 = Router::new().route(
                "/3/tv/changes",
                get(|| async { (StatusCode::UNAUTHORIZED, "Unauthorized").into_response() }),
            );
            let (url_401, s_401) = spawn_mock_server(app_401).await;
            let client_401 = TmdbChangesClient::new().with_base_url(url_401);
            let err_401 = client_401
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap_err();
            s_401.abort();
            assert!(matches!(err_401, EngineError::ConnectionFailed(ref m) if m.contains("401")));

            let app_500 = Router::new().route(
                "/3/tv/changes",
                get(|| async {
                    (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response()
                }),
            );
            let (url_500, s_500) = spawn_mock_server(app_500).await;
            let client_500 = TmdbChangesClient::new().with_base_url(url_500);
            let err_500 = client_500
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap_err();
            s_500.abort();
            assert!(matches!(err_500, EngineError::ConnectionFailed(ref m) if m.contains("500")));

            let app_bad_json = Router::new().route(
                "/3/tv/changes",
                get(|| async { (StatusCode::OK, "not-valid-json").into_response() }),
            );
            let (url_json, s_json) = spawn_mock_server(app_bad_json).await;
            let client_json = TmdbChangesClient::new().with_base_url(url_json);
            let err_json = client_json
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap_err();
            s_json.abort();
            assert!(matches!(err_json, EngineError::ConnectionFailed(_)));

            assert!(client_json
                .fetch_changed_show_ids("", "2026-10-18")
                .await
                .is_err());
            assert!(client_json
                .fetch_changed_show_ids("2026-10-17", "   ")
                .await
                .is_err());
        }
    }

    mod given_auth_and_trait_integration_and_edge_cases {
        use super::*;
        use axum::http::HeaderMap;
        use engine::config::MockConfigStore;
        use engine::tmdb::TmdbClient;
        use engine::traits::{ConfigStore, TmdbChangesProvider};
        use std::sync::Arc;
        use std::time::Duration;

        #[tokio::test]
        async fn it_supports_config_store_api_key_jwt_bearer_and_trait_dispatch() {
            let app = Router::new().route(
                "/3/tv/changes",
                get(
                    |headers: HeaderMap, Query(params): Query<HashMap<String, String>>| async move {
                        let auth_header = headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_string);
                        let query_key = params.get("api_key").cloned();

                        if auth_header.as_deref() == Some("Bearer eyJhbGciOiJIUzI1NiJ9.jwt_token")
                            || query_key.as_deref() == Some("stored_config_key")
                        {
                            Json(serde_json::json!({
                                "results": [{ "id": 777 }],
                                "page": 1,
                                "total_pages": 1
                            }))
                        } else {
                            Json(serde_json::json!({
                                "results": [],
                                "page": 1,
                                "total_pages": 0
                            }))
                        }
                    },
                ),
            );

            let (base_url, server) = spawn_mock_server(app).await;

            // 1. ConfigStore key resolution + /3 base_url suffix + rate_limit_delay builder
            let config_store = Arc::new(MockConfigStore::new());
            config_store
                .set_tmdb_api_key("stored_config_key")
                .await
                .unwrap();

            let client_with_store = TmdbChangesClient::default()
                .with_base_url(format!("{base_url}/3"))
                .with_config_store(config_store)
                .with_client(reqwest::Client::new())
                .with_rate_limit_delay(Duration::from_millis(5));

            assert_eq!(client_with_store.base_url(), format!("{base_url}/3"));
            assert_eq!(
                client_with_store.rate_limit_delay(),
                Duration::from_millis(5)
            );
            assert!(format!("{client_with_store:?}").contains("TmdbChangesClient"));

            let trait_ref: &dyn TmdbChangesProvider = &client_with_store;
            let ids = trait_ref
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap();
            assert_eq!(ids, vec!["777".to_string()]);

            // 2. JWT Bearer token via TmdbClient & TmdbChangesProvider trait
            let tmdb_client = TmdbClient::new()
                .with_base_url(&base_url)
                .with_api_key("eyJhbGciOiJIUzI1NiJ9.jwt_token");
            assert_eq!(
                tmdb_client.api_key(),
                Some("eyJhbGciOiJIUzI1NiJ9.jwt_token")
            );

            let ids_via_tmdb_client = tmdb_client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap();
            assert_eq!(ids_via_tmdb_client, vec!["777".to_string()]);

            let tmdb_trait_ref: &dyn TmdbChangesProvider = &tmdb_client;
            let ids_via_trait = tmdb_trait_ref
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap();
            assert_eq!(ids_via_trait, vec!["777".to_string()]);

            let converted: TmdbChangesClient = tmdb_client.into();
            assert_eq!(
                converted.resolve_api_key().await.as_deref(),
                Some("eyJhbGciOiJIUzI1NiJ9.jwt_token")
            );

            // 3. Unauthenticated fallback hits empty results branch cleanly
            let unauth_client = TmdbChangesClient::new().with_base_url(&base_url);
            assert_eq!(unauth_client.resolve_api_key().await, None);
            let empty_ids = unauth_client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap();
            assert!(empty_ids.is_empty());

            server.abort();
        }

        #[tokio::test]
        async fn it_handles_missing_results_field_and_rate_limit_pacing_across_pages() {
            let app = Router::new().route(
                "/3/tv/changes",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    let page = params
                        .get("page")
                        .and_then(|p| p.parse::<u32>().ok())
                        .unwrap_or(1);
                    if page == 1 {
                        Json(serde_json::json!({
                            "results": [{ "id": 501 }],
                            "page": 1,
                            "total_pages": 2
                        }))
                    } else {
                        Json(serde_json::json!({
                            "page": 2,
                            "total_pages": 2
                        }))
                    }
                }),
            );

            let (base_url, server) = spawn_mock_server(app).await;
            let client = TmdbChangesClient::new()
                .with_base_url(base_url)
                .with_rate_limit_delay(Duration::from_millis(5));

            let ids = client
                .fetch_changed_show_ids("2026-10-17", "2026-10-18")
                .await
                .unwrap();
            server.abort();

            assert_eq!(ids, vec!["501".to_string()]);
        }
    }
}
