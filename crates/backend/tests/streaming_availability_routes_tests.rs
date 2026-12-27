use std::sync::Arc;

use axum::{
    body::Body,
    http::{HeaderMap, Request, StatusCode},
    routing::get,
    Router,
};
use backend::{create_router, ServerState};
use engine::{
    traits::{StorageEngine, StreamingAvailabilityStore},
    MockConfigStore, SqliteEngine, StreamingAvailabilityClient,
};
use tempfile::TempDir;
use tower::ServiceExt;

#[tokio::test]
async fn streaming_availability_and_epg_config_routes_roundtrip() {
    let dir = TempDir::new().unwrap();
    let engine = Arc::new(SqliteEngine::new(dir.path().join("routes.db")));
    engine.initialize().await.unwrap();

    let mock_json = r#"{
        "changes": [
            {
                "changeType": "upcoming",
                "itemType": "season",
                "showId": "hp",
                "showType": "series",
                "season": 3,
                "service": { "id": "disney", "name": "Disney+" },
                "streamingOptionType": "sub",
                "timestamp": 1799236800
            }
        ],
        "shows": {
            "hp": { "id": "hp", "tmdbId": "tv/226637", "title": "High Potential" }
        },
        "hasMore": false
    }"#;

    let mock_app = Router::new().route(
        "/changes",
        get(move |headers: HeaderMap| async move {
            let valid = headers
                .get("X-API-Key")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v == "motn-secret-key");
            if !valid {
                return (StatusCode::UNAUTHORIZED, "unauthorized".to_string());
            }
            (StatusCode::OK, mock_json.to_string())
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });

    let config_store = Arc::new(MockConfigStore::new());
    let sa_client =
        Arc::new(StreamingAvailabilityClient::new().with_base_url(format!("http://{addr}")));

    let state = ServerState::with_catalog(
        engine.clone(),
        engine.clone(),
        engine.clone(),
        engine.clone(),
        config_store.clone(),
        Arc::new(engine::MockTmdbValidator::new(true)),
        Arc::new(engine::MockScheduleProvider::new()),
        Arc::new(engine::MockMetadataProvider::new()),
        Arc::new(engine::MockTmdbSeeder::new()),
    )
    .with_epg_store(engine.clone())
    .with_streaming_availability_store(engine.clone())
    .with_streaming_availability_client(sa_client);

    let app = create_router(state);

    // 1. GET /api/v1/config/epg includes default_urls + programme_count
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/config/epg")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let epg_body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let epg_json: serde_json::Value = serde_json::from_slice(&epg_body).unwrap();
    assert_eq!(epg_json["default_urls"].as_array().unwrap().len(), 2);
    assert_eq!(epg_json["programme_count"], 0);

    // 2. GET /api/v1/config/streaming-availability initially unconfigured
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/config/streaming-availability")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let cfg: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(cfg["is_configured"], false);
    assert!(cfg.get("api_key").is_none());

    // 3. POST /api/v1/schedule/streaming-availability/sync without key -> 400 BAD_REQUEST
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/schedule/streaming-availability/sync")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 4. POST /api/v1/config/streaming-availability saves key without echoing raw key
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/config/streaming-availability")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({ "api_key": "motn-secret-key", "use_rapidapi": false })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let save_body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let save_str = String::from_utf8(save_body.to_vec()).unwrap();
    assert!(!save_str.contains("motn-secret-key"));
    let save_json: serde_json::Value = serde_json::from_str(&save_str).unwrap();
    assert_eq!(save_json["is_configured"], true);

    // 5. POST /api/v1/schedule/streaming-availability/sync succeeds
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/schedule/streaming-availability/sync")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let sync_body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let sync_json: serde_json::Value = serde_json::from_slice(&sync_body).unwrap();
    assert_eq!(sync_json["status"], "ok");
    assert_eq!(sync_json["synced_items"], 1);
    assert!(engine
        .get_streaming_availability_sync_metadata()
        .await
        .unwrap()
        .is_some());

    // 6. Clear key clears stored metadata & motn:% items
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/config/streaming-availability")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({ "clear_key": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(engine
        .get_streaming_availability_sync_metadata()
        .await
        .unwrap()
        .is_none());

    handle.abort();
}
