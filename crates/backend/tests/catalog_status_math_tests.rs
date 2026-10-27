use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use std::sync::Arc;
use tower::ServiceExt;

use backend::create_router;
use backend::state::ServerState;
use engine::sqlite::SqliteEngine;
use engine::traits::{CatalogStore, StorageEngine};
use shared::models::CatalogStatusResponse;

#[tokio::test]
async fn given_unavailable_shows_when_stats_queried_then_detailed_shows_includes_404_shows() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_stats_unavailable.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // Insert 3 shows: one detailed (1), one unavailable (2), one pending (0)
    sqlx::query(
        r#"
        INSERT INTO shows (id, title, metadata_status, poster_status, needs_update)
        VALUES
            ('show_detailed', 'Show Detailed', 1, 0, 0),
            ('show_unavailable', 'Show Unavailable 404', 2, 0, 0),
            ('show_pending', 'Show Pending', 0, 0, 0)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let stats = engine.get_catalog_stats().await.unwrap();
    assert_eq!(stats.total_shows, 3);
    // Shows with metadata_status = 1 AND metadata_status = 2 (Unavailable) must both count as detailed_shows
    assert_eq!(
        stats.detailed_shows, 2,
        "detailed_shows must count both metadata_status 1 and 2"
    );
}

#[tokio::test]
async fn given_shows_with_needs_update_when_stats_queried_then_reports_pending_updates() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir
        .path()
        .join("test_catalog_stats_pending_updates.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // Insert shows: 2 with needs_update = 1, 1 with needs_update = 0
    sqlx::query(
        r#"
        INSERT INTO shows (id, title, metadata_status, poster_status, needs_update)
        VALUES
            ('show_stale_1', 'Stale Show 1', 1, 0, 1),
            ('show_stale_2', 'Stale Show 2', 1, 0, 1),
            ('show_fresh', 'Fresh Show', 1, 0, 0)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let stats = engine.get_catalog_stats().await.unwrap();
    assert_eq!(stats.total_shows, 3);
    assert_eq!(
        stats.pending_updates, 2,
        "pending_updates must match count of shows with needs_update = 1"
    );
}

#[tokio::test]
async fn given_pending_updates_and_unavailable_shows_when_status_requested_then_endpoint_returns_pending_updates_and_aligned_stats(
) {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_status_endpoint.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    let pool = sqlite_engine.pool().await.unwrap();

    sqlx::query(
        r#"
        INSERT INTO shows (id, title, metadata_status, poster_status, needs_update)
        VALUES
            ('show_detailed', 'Detailed Show', 1, 1, 0),
            ('show_404', 'Unavailable Show', 2, 0, 1),
            ('show_normal', 'Normal Show', 0, 0, 0)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let state = ServerState::with_engine(sqlite_engine.clone()).with_catalog_store(sqlite_engine);
    let app = create_router(state);

    let request = Request::builder()
        .uri("/api/v1/catalog/status")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body = response.into_body().collect().await.unwrap().to_bytes();
    let status: CatalogStatusResponse = serde_json::from_slice(&body).unwrap();

    assert_eq!(status.total_shows, 3);
    assert_eq!(status.pending_updates, 1);
    assert_eq!(status.stats.pending_updates, 1);
    assert_eq!(status.stats.detailed_shows, 2);
}

#[tokio::test]
async fn given_shows_with_posters_and_backdrops_when_stats_queried_then_cached_images_and_total_images_include_backdrops(
) {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_artwork_stats.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // 2 shows: show_1 has cached poster (1) and cached backdrop (1).
    // show_2 has remote poster (0) and remote backdrop (0).
    sqlx::query(
        r#"
        INSERT INTO shows (id, title, metadata_status, poster_status, needs_update)
        VALUES
            ('show_1', 'Show 1', 1, 1, 0),
            ('show_2', 'Show 2', 1, 0, 0)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO show_details (show_id, backdrop_url, backdrop_status)
        VALUES
            ('show_1', 'https://image.tmdb.org/t/p/original/back1.jpg', 1),
            ('show_2', 'https://image.tmdb.org/t/p/original/back2.jpg', 0)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let stats = engine.get_catalog_stats().await.unwrap();
    assert_eq!(stats.total_shows, 2);
    // 2 shows * 2 artwork targets per show = 4 total images
    assert_eq!(stats.total_images, 4);
    // 1 cached poster + 1 cached backdrop = 2 cached images
    assert_eq!(stats.cached_images, 2);
}
