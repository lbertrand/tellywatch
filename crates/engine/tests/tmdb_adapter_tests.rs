use std::time::Duration;

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use engine::shell::tmdb_adapter::{
    map_tmdb_id_to_provider, TmdbScheduleAdapter, DEFAULT_TMDB_BASE_URL,
};
use engine::traits::MetadataProvider;
use tokio::net::TcpListener;

async fn spawn_test_server(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("Failed to bind ephemeral test server port");
    let addr = listener.local_addr().expect("Failed to get local address");
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("Test server failed");
    });
    format!("http://{}", addr)
}

#[tokio::test]
async fn test_adapter_builder_and_getters() {
    let client = reqwest::Client::new();
    let adapter = TmdbScheduleAdapter::new()
        .with_base_url("https://custom.api.tmdb.org")
        .with_timeout(Duration::from_secs(5))
        .with_client(client);

    assert_eq!(adapter.base_url(), "https://custom.api.tmdb.org");

    let default_adapter = TmdbScheduleAdapter::default();
    assert_eq!(default_adapter.base_url(), DEFAULT_TMDB_BASE_URL);
}

#[tokio::test]
async fn test_empty_key_returns_connection_failed() {
    let adapter = TmdbScheduleAdapter::new();
    let res = adapter
        .fetch_streaming_schedule("   ", &["apple_tv_plus".into()])
        .await;
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("empty or missing"));
}

#[tokio::test]
async fn test_unmapped_provider_skipped() {
    let adapter = TmdbScheduleAdapter::new().with_base_url("http://127.0.0.1:1");
    let res = adapter
        .fetch_streaming_schedule("key", &["nonexistent_provider".into()])
        .await;
    assert!(res.is_ok());
    assert_eq!(res.unwrap().len(), 0);
}

#[tokio::test]
async fn test_non_success_response_returns_error() {
    let app = Router::new().route(
        "/3/discover/tv",
        get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "Server Error").into_response() }),
    );
    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let res = adapter
        .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
        .await;
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("HTTP 500"));
}

#[tokio::test]
async fn test_invalid_json_returns_database_error() {
    let app = Router::new().route(
        "/3/discover/tv",
        get(|| async {
            (
                StatusCode::OK,
                [("content-type", "application/json")],
                "not-valid-json",
            )
                .into_response()
        }),
    );
    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let res = adapter
        .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
        .await;
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("Failed to parse"));
}

#[test]
fn test_map_tmdb_id_to_provider_all_variants() {
    assert_eq!(
        map_tmdb_id_to_provider(2),
        Some(("apple_tv_plus", "Apple TV+", false))
    );
    assert_eq!(
        map_tmdb_id_to_provider(8),
        Some(("netflix_uk", "Netflix UK", false))
    );
    assert_eq!(
        map_tmdb_id_to_provider(9),
        Some(("prime_video_uk", "Prime Video UK", false))
    );
    assert_eq!(
        map_tmdb_id_to_provider(29),
        Some(("sky_tv", "Sky TV", false))
    );
    assert_eq!(
        map_tmdb_id_to_provider(38),
        Some(("bbc_iplayer", "BBC iPlayer", true))
    );
    assert_eq!(map_tmdb_id_to_provider(39), Some(("now_tv", "NOW", false)));
    assert_eq!(map_tmdb_id_to_provider(41), Some(("itvx", "ITVX", true)));
    assert_eq!(
        map_tmdb_id_to_provider(103),
        Some(("channel4", "Channel 4", true))
    );
    assert_eq!(
        map_tmdb_id_to_provider(337),
        Some(("disney_plus_uk", "Disney+ UK", false))
    );
    assert_eq!(map_tmdb_id_to_provider(9999), None);
}

#[tokio::test]
async fn test_fetch_streaming_schedule_network_failure() {
    let adapter = TmdbScheduleAdapter::new()
        .with_base_url("http://127.0.0.1:1")
        .with_timeout(Duration::from_millis(50));
    let res = adapter
        .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
        .await;
    assert!(res.is_err());
    assert!(res
        .unwrap_err()
        .to_string()
        .contains("network request failed"));
}

#[tokio::test]
async fn test_fetch_streaming_schedule_handles_fallback_fields() {
    let app = Router::new().route(
        "/3/discover/tv",
        get(|| async {
            let body = r#"{
                "page": 1,
                "results": [
                    {
                        "id": 101,
                        "name": null,
                        "first_air_date": null,
                        "poster_path": "https://custom-cdn.com/show.jpg"
                    },
                    {
                        "id": 102,
                        "name": "Show Without Poster",
                        "first_air_date": "2024-05-15",
                        "poster_path": null
                    }
                ]
            }"#;
            (StatusCode::OK, [("content-type", "application/json")], body).into_response()
        }),
    );
    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let items = adapter
        .fetch_streaming_schedule("key", &["apple_tv_plus".into()])
        .await
        .unwrap();

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].show_title, "Unknown Show");
    assert_eq!(items[0].air_date, "");
    assert_eq!(
        items[0].poster_url.as_deref(),
        Some("https://custom-cdn.com/show.jpg")
    );
    assert_eq!(items[1].show_title, "Show Without Poster");
    assert_eq!(items[1].poster_url, None);
}

#[tokio::test]
async fn test_fetch_watch_providers_success() {
    let app = Router::new().route(
        "/3/watch/providers/tv",
        get(
            |axum::extract::Query(params): axum::extract::Query<
                std::collections::HashMap<String, String>,
            >| async move {
                assert_eq!(params.get("watch_region").map(|s| s.as_str()), Some("GB"));
                assert_eq!(
                    params.get("api_key").map(|s| s.as_str()),
                    Some("test_api_key")
                );

                let body = r#"{
                "results": [
                    {
                        "provider_id": 8,
                        "provider_name": "Netflix",
                        "logo_path": "/pbpMk2JmcoNnQwx5JGpXngfoWtp.jpg",
                        "display_priority": 1
                    },
                    {
                        "provider_id": 337,
                        "provider_name": "Disney Plus",
                        "logo_path": "/7rwgEs15tFwyR9NPQ5vpzxTj19Q.jpg",
                        "display_priority": 2
                    }
                ]
            }"#;
                (StatusCode::OK, [("content-type", "application/json")], body).into_response()
            },
        ),
    );
    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new()
        .with_base_url(base_url)
        .with_region("GB");

    assert_eq!(adapter.region(), "GB");

    let providers = adapter
        .fetch_watch_providers("test_api_key", "GB")
        .await
        .expect("fetch_watch_providers should succeed");

    assert_eq!(providers.len(), 2);
    assert_eq!(providers[0].provider_id, 8);
    assert_eq!(providers[0].provider_name, "Netflix");
    assert_eq!(
        providers[0].logo_path.as_deref(),
        Some("/pbpMk2JmcoNnQwx5JGpXngfoWtp.jpg")
    );
    assert_eq!(providers[0].display_priority, Some(1));

    assert_eq!(providers[1].provider_id, 337);
    assert_eq!(providers[1].provider_name, "Disney Plus");
}

#[tokio::test]
async fn test_fetch_watch_providers_unauthorized_and_rate_limited() {
    let app = Router::new()
        .route(
            "/401/3/watch/providers/tv",
            get(|| async { (StatusCode::UNAUTHORIZED, "Unauthorized").into_response() }),
        )
        .route(
            "/429/3/watch/providers/tv",
            get(|| async { (StatusCode::TOO_MANY_REQUESTS, "Rate limited").into_response() }),
        );
    let base_url = spawn_test_server(app).await;

    let adapter_401 = TmdbScheduleAdapter::new().with_base_url(format!("{base_url}/401"));
    let res_401 = adapter_401.fetch_watch_providers("bad_key", "GB").await;
    assert!(res_401.is_err());
    assert!(res_401.unwrap_err().to_string().contains("HTTP 401"));

    let adapter_429 = TmdbScheduleAdapter::new().with_base_url(format!("{base_url}/429"));
    let res_429 = adapter_429.fetch_watch_providers("key", "GB").await;
    assert!(res_429.is_err());
    assert!(res_429.unwrap_err().to_string().contains("HTTP 429"));

    let adapter = TmdbScheduleAdapter::new();
    let res_empty = adapter.fetch_watch_providers("  ", "GB").await;
    assert!(res_empty.is_err());
    assert!(res_empty
        .unwrap_err()
        .to_string()
        .contains("empty or missing"));
}

#[tokio::test]
async fn test_fetch_watch_providers_bearer_token_and_error_paths() {
    let app = Router::new()
        .route(
            "/bearer/3/watch/providers/tv",
            get(|headers: axum::http::HeaderMap| async move {
                let auth = headers
                    .get("authorization")
                    .and_then(|h| h.to_str().ok())
                    .unwrap_or_default();
                assert!(auth.starts_with("Bearer eyJ"));
                let body = r#"{"results": []}"#;
                (StatusCode::OK, [("content-type", "application/json")], body).into_response()
            }),
        )
        .route(
            "/500/3/watch/providers/tv",
            get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "Server Error").into_response() }),
        )
        .route(
            "/invalid_json/3/watch/providers/tv",
            get(|| async {
                (
                    StatusCode::OK,
                    [("content-type", "application/json")],
                    "not json",
                )
                    .into_response()
            }),
        );
    let base_url = spawn_test_server(app).await;

    // 1. Bearer token
    let adapter_bearer = TmdbScheduleAdapter::new().with_base_url(format!("{base_url}/bearer"));
    let res_bearer = adapter_bearer
        .fetch_watch_providers("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.e30.fake", "GB")
        .await;
    assert!(res_bearer.is_ok());

    // 2. HTTP 500
    let adapter_500 = TmdbScheduleAdapter::new().with_base_url(format!("{base_url}/500"));
    let res_500 = adapter_500.fetch_watch_providers("key", "GB").await;
    assert!(res_500.is_err());
    assert!(res_500.unwrap_err().to_string().contains("HTTP 500"));

    // 3. Invalid JSON
    let adapter_json = TmdbScheduleAdapter::new().with_base_url(format!("{base_url}/invalid_json"));
    let res_json = adapter_json.fetch_watch_providers("key", "GB").await;
    assert!(res_json.is_err());
    assert!(res_json
        .unwrap_err()
        .to_string()
        .contains("Failed to parse TMDB watch providers JSON"));

    // 4. Network error (port 1 unlikely to be open)
    let adapter_net = TmdbScheduleAdapter::new().with_base_url("http://127.0.0.1:1");
    let res_net = adapter_net.fetch_watch_providers("key", "GB").await;
    assert!(res_net.is_err());
    assert!(res_net
        .unwrap_err()
        .to_string()
        .contains("network request failed"));
}

#[tokio::test]
async fn test_tmdb_adapter_relative_poster_path_and_paramount_plus() {
    let app = Router::new().route(
        "/3/discover/tv",
        get(|| async {
            let body = r#"{
                "page": 1,
                "results": [
                    {
                        "id": 888,
                        "name": "Paramount Show",
                        "first_air_date": "2026-05-01",
                        "poster_path": "/relative_poster.jpg",
                        "overview": "A show on Paramount+"
                    }
                ]
            }"#;
            (StatusCode::OK, [("content-type", "application/json")], body).into_response()
        }),
    );
    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let items = adapter
        .fetch_streaming_schedule("key", &["paramount_plus".into()])
        .await
        .unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].show_title, "Paramount Show");
    assert_eq!(
        items[0].poster_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w500/relative_poster.jpg")
    );
    assert_eq!(items[0].provider_name, "Paramount+");
}
