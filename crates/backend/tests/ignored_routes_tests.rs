use std::sync::Arc;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use backend::{create_router, ServerState};
use engine::{traits::StorageEngine, SqliteEngine};
use http_body_util::BodyExt;
use shared::models::IgnoredShowEntry;
use tempfile::TempDir;
use tower::ServiceExt;

#[tokio::test]
async fn ignored_routes_crud_roundtrip_and_validation() {
    let dir = TempDir::new().unwrap();
    let engine = Arc::new(SqliteEngine::new(dir.path().join("test.db")));
    engine.initialize().await.unwrap();

    let state = ServerState::with_engine(engine.clone()).with_ignored_show_store(engine.clone());
    let app = create_router(state);

    // 1. Empty payload -> 400 Bad Request
    let bad_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ignored")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"title":"   "}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

    // 2. Add ignored show -> 200 OK
    let add_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ignored")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"show_id":"101","title":"EastEnders","poster_url":null}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(add_resp.status(), StatusCode::OK);
    let added_bytes = add_resp.into_body().collect().await.unwrap().to_bytes();
    let added: IgnoredShowEntry = serde_json::from_slice(&added_bytes).unwrap();
    assert_eq!(added.show_id.as_deref(), Some("101"));
    assert_eq!(added.title, "EastEnders");

    // 3. List ignored shows -> contains EastEnders
    let list_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/ignored")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_resp.status(), StatusCode::OK);
    let list_bytes = list_resp.into_body().collect().await.unwrap().to_bytes();
    let items: Vec<IgnoredShowEntry> = serde_json::from_slice(&list_bytes).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, added.id);

    // 4. Delete by ID -> 200 OK, second delete -> 404 Not Found
    let del_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/ignored/{}", added.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::OK);

    let del_missing = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/ignored/{}", added.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_missing.status(), StatusCode::NOT_FOUND);

    // 5. Add again and remove by key
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ignored")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"title":"Daytime Quiz"}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    let remove_key_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/ignored/remove")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"title":"daytime quiz"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(remove_key_resp.status(), StatusCode::OK);
    let rk_bytes = remove_key_resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let rk_json: serde_json::Value = serde_json::from_slice(&rk_bytes).unwrap();
    assert_eq!(rk_json["removed"], 1);
}
