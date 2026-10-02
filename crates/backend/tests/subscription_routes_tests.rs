use axum::body::Body;
use axum::http::{Request, StatusCode};
use backend::{create_router, ServerState};
use engine::SqliteEngine;
use engine::StorageEngine;
use http_body_util::BodyExt;
use shared::models::{ProviderInfo, SubscriptionUpdateRequest};
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn test_get_subscriptions_returns_200_with_all_uk_providers() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_routes_get.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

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
        .uri("/api/v1/config/subscriptions")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body = response.into_body().collect().await.unwrap().to_bytes();
    let providers: Vec<ProviderInfo> = serde_json::from_slice(&body).unwrap();
    assert_eq!(providers.len(), 3);

    // All should be enabled by default
    assert!(providers.iter().all(|p| p.is_enabled));
}

#[tokio::test]
async fn test_post_subscriptions_valid_updates_state() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_routes_post.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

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

    let update_payload = SubscriptionUpdateRequest {
        enabled_provider_ids: vec!["bbc_iplayer".to_string(), "channel4".to_string()],
    };

    let request = Request::builder()
        .uri("/api/v1/config/subscriptions")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_string(&update_payload).unwrap()))
        .unwrap();

    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // Verify GET reflects the update
    let get_request = Request::builder()
        .uri("/api/v1/config/subscriptions")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let get_response = app.oneshot(get_request).await.unwrap();
    assert_eq!(get_response.status(), StatusCode::OK);

    let body = get_response.into_body().collect().await.unwrap().to_bytes();
    let providers: Vec<ProviderInfo> = serde_json::from_slice(&body).unwrap();

    let enabled: Vec<String> = providers
        .into_iter()
        .filter(|p| p.is_enabled)
        .map(|p| p.id)
        .collect();

    assert_eq!(enabled.len(), 2);
    assert!(enabled.contains(&"bbc_iplayer".to_string()));
    assert!(enabled.contains(&"channel4".to_string()));
}

#[tokio::test]
async fn test_post_subscriptions_invalid_returns_400_and_preserves_state() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_routes_invalid.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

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

    // Initial state: all 9 enabled
    let update_payload = SubscriptionUpdateRequest {
        enabled_provider_ids: vec!["unknown_service".to_string()],
    };

    let request = Request::builder()
        .uri("/api/v1/config/subscriptions")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_string(&update_payload).unwrap()))
        .unwrap();

    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // Verify GET still has all 9 enabled
    let get_request = Request::builder()
        .uri("/api/v1/config/subscriptions")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let get_response = app.oneshot(get_request).await.unwrap();
    let body = get_response.into_body().collect().await.unwrap().to_bytes();
    let providers: Vec<ProviderInfo> = serde_json::from_slice(&body).unwrap();

    assert_eq!(providers.len(), 3);
    assert!(providers.iter().all(|p| p.is_enabled));
}

#[tokio::test]
async fn test_subscription_routes_internal_server_error() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("uninit_routes.db");
    // Do NOT initialize sqlite_engine so operations return EngineError::ConnectionFailed
    let uninit_engine = Arc::new(SqliteEngine::new(&db_path));

    let state = ServerState::new(
        uninit_engine.clone(),
        uninit_engine.clone(),
        uninit_engine.clone(),
        Arc::new(engine::MockConfigStore::new()),
        Arc::new(engine::MockTmdbValidator::new(true)),
        Arc::new(engine::MockScheduleProvider::new()),
        Arc::new(engine::shell::MockMetadataProvider::new()),
    );

    let app = create_router(state);

    // 1. GET returns 500
    let get_req = Request::builder()
        .uri("/api/v1/config/subscriptions")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let get_resp = app.clone().oneshot(get_req).await.unwrap();
    assert_eq!(get_resp.status(), StatusCode::INTERNAL_SERVER_ERROR);

    // 2. POST returns 500
    let payload = SubscriptionUpdateRequest {
        enabled_provider_ids: vec!["bbc_iplayer".to_string()],
    };
    let post_req = Request::builder()
        .uri("/api/v1/config/subscriptions")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_string(&payload).unwrap()))
        .unwrap();
    let post_resp = app.oneshot(post_req).await.unwrap();
    assert_eq!(post_resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
}
