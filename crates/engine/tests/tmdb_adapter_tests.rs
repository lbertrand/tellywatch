use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use engine::shell::tmdb_adapter::{map_provider_to_tmdb_id, TmdbScheduleAdapter};
use engine::traits::MetadataProvider;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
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

#[test]
fn test_map_provider_to_tmdb_id_mappings() {
    assert_eq!(map_provider_to_tmdb_id("apple_tv_plus"), Some(2));
    assert_eq!(map_provider_to_tmdb_id("netflix_uk"), Some(8));
    assert_eq!(map_provider_to_tmdb_id("prime_video_uk"), Some(9));
    assert_eq!(map_provider_to_tmdb_id("sky_tv"), Some(29));
    assert_eq!(map_provider_to_tmdb_id("bbc_iplayer"), Some(38));
    assert_eq!(map_provider_to_tmdb_id("now_tv"), Some(39));
    assert_eq!(map_provider_to_tmdb_id("itvx"), Some(41));
    assert_eq!(map_provider_to_tmdb_id("channel4"), Some(103));
    assert_eq!(map_provider_to_tmdb_id("disney_plus_uk"), Some(337));
    assert_eq!(map_provider_to_tmdb_id("paramount_plus"), Some(531));
    assert_eq!(map_provider_to_tmdb_id("unknown_provider"), None);
}

#[tokio::test]
async fn test_fetch_streaming_schedule_queries_discover_tv_with_apple_tv_provider_and_parses_items()
{
    let request_count = Arc::new(AtomicUsize::new(0));
    let count_clone = request_count.clone();

    let app = Router::new().route(
        "/3/discover/tv",
        get(
            move |axum::extract::Query(params): axum::extract::Query<
                std::collections::HashMap<String, String>,
            >| {
                let counter = count_clone.clone();
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(params.get("watch_region").map(|s| s.as_str()), Some("GB"));
                    assert_eq!(
                        params.get("with_watch_providers").map(|s| s.as_str()),
                        Some("2")
                    );
                    assert_eq!(
                        params.get("api_key").map(|s| s.as_str()),
                        Some("test_tmdb_key")
                    );

                    let body = r#"{
                    "page": 1,
                    "results": [
                        {
                            "id": 94997,
                            "name": "Slow Horses",
                            "overview": "A dysfunctional team of MI5 agents...",
                            "first_air_date": "2024-05-13",
                            "poster_path": "/slow_horses.jpg",
                            "vote_average": 8.1
                        }
                    ],
                    "total_pages": 1,
                    "total_results": 1
                }"#;
                    (StatusCode::OK, [("content-type", "application/json")], body).into_response()
                }
            },
        ),
    );

    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let providers = vec!["apple_tv_plus".to_string()];
    let items = adapter
        .fetch_streaming_schedule("test_tmdb_key", &providers)
        .await
        .expect("Fetch streaming schedule failed");

    assert_eq!(request_count.load(Ordering::SeqCst), 1);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "tmdb_94997");
    assert_eq!(items[0].show_title, "Slow Horses");
    assert_eq!(items[0].provider_id, "apple_tv_plus");
    assert_eq!(items[0].provider_name, "Apple TV+");
    assert!(!items[0].is_free_to_air);
    assert_eq!(items[0].air_date, "2024-05-13");
    assert_eq!(
        items[0].poster_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg")
    );
    assert_eq!(
        items[0].deep_link.as_deref(),
        Some("https://www.themoviedb.org/tv/94997")
    );
}

#[tokio::test]
async fn test_fetch_streaming_schedule_returns_error_on_tmdb_429_rate_limit() {
    let app = Router::new().route(
        "/3/discover/tv",
        get(|| async {
            (
                StatusCode::TOO_MANY_REQUESTS,
                [("content-type", "application/json")],
                r#"{"status_message":"Rate limit exceeded"}"#,
            )
                .into_response()
        }),
    );

    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let providers = vec!["apple_tv_plus".to_string()];
    let result = adapter
        .fetch_streaming_schedule("test_tmdb_key", &providers)
        .await;

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.to_string().contains("429"));
}

#[tokio::test]
async fn test_fetch_streaming_schedule_returns_error_on_tmdb_401_unauthorized() {
    let app = Router::new().route(
        "/3/discover/tv",
        get(|| async {
            (
                StatusCode::UNAUTHORIZED,
                [("content-type", "application/json")],
                r#"{"status_message":"Invalid API key"}"#,
            )
                .into_response()
        }),
    );

    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let providers = vec!["apple_tv_plus".to_string()];
    let result = adapter
        .fetch_streaming_schedule("invalid_key", &providers)
        .await;

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.to_string().contains("401"));
}

#[tokio::test]
async fn test_fetch_streaming_schedule_empty_providers_returns_empty_vec_without_network() {
    let adapter = TmdbScheduleAdapter::new().with_base_url("http://127.0.0.1:1");
    let result = adapter.fetch_streaming_schedule("key", &[]).await;
    assert_eq!(result.unwrap().len(), 0);
}

#[tokio::test]
async fn test_fetch_streaming_schedule_bearer_auth_header() {
    let app = Router::new().route(
        "/3/discover/tv",
        get(|headers: axum::http::HeaderMap| async move {
            let auth = headers.get("authorization").and_then(|v| v.to_str().ok());
            if auth == Some("Bearer eyJhbGciOiJIUzI1NiJ9.valid_token") {
                (
                    StatusCode::OK,
                    [("content-type", "application/json")],
                    r#"{"results":[]}"#,
                )
                    .into_response()
            } else {
                (StatusCode::UNAUTHORIZED, "Unauthorized").into_response()
            }
        }),
    );

    let base_url = spawn_test_server(app).await;
    let adapter = TmdbScheduleAdapter::new().with_base_url(base_url);

    let providers = vec!["apple_tv_plus".to_string()];
    let result = adapter
        .fetch_streaming_schedule("eyJhbGciOiJIUzI1NiJ9.valid_token", &providers)
        .await;

    assert!(result.is_ok());
}
