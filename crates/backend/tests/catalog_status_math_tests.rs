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
async fn given_unavailable_shows_when_stats_queried_then_detailed_shows_counts_show_details() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_stats_unavailable.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // Insert 3 shows: 2 with show_details, 1 without
    sqlx::query(
        r#"
        INSERT INTO shows (id, title)
        VALUES
            ('show_detailed', 'Show Detailed'),
            ('show_unavailable', 'Show Unavailable 404'),
            ('show_pending', 'Show Pending')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO show_details (show_id, status)
        VALUES
            ('show_detailed', 'Ended'),
            ('show_unavailable', 'Canceled')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let stats = engine.get_catalog_stats().await.unwrap();
    assert_eq!(stats.total_shows, 3);
    assert_eq!(
        stats.detailed_shows, 2,
        "detailed_shows must count shows with show_details"
    );
}

#[tokio::test]
async fn given_shows_with_pending_jobs_when_stats_queried_then_reports_pending_updates() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir
        .path()
        .join("test_catalog_stats_pending_updates.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    sqlx::query(
        r#"
        INSERT INTO shows (id, title)
        VALUES
            ('show_stale_1', 'Stale Show 1'),
            ('show_stale_2', 'Stale Show 2'),
            ('show_fresh', 'Fresh Show')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    // Delete auto-triggered jobs and insert exactly 2 pending jobs
    sqlx::query("DELETE FROM tmdb_jobs").execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM image_jobs").execute(&pool).await.unwrap();

    sqlx::query(
        r#"
        INSERT INTO tmdb_jobs (priority, job_type, show_id, status)
        VALUES
            (10, 'show', 'show_stale_1', 0),
            (10, 'show', 'show_stale_2', 0)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let stats = engine.get_catalog_stats().await.unwrap();
    assert_eq!(stats.total_shows, 3);
    assert_eq!(
        stats.pending_updates, 2,
        "pending_updates must match count of jobs with status = 0"
    );
}

#[tokio::test]
async fn given_pending_updates_when_status_requested_then_endpoint_returns_pending_updates_and_aligned_stats(
) {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_status_endpoint.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    let pool = sqlite_engine.pool().await.unwrap();

    sqlx::query(
        r#"
        INSERT INTO shows (id, title)
        VALUES
            ('show_detailed', 'Detailed Show'),
            ('show_404', 'Unavailable Show'),
            ('show_normal', 'Normal Show')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO show_details (show_id, status)
        VALUES
            ('show_detailed', 'Returning Series'),
            ('show_404', 'Ended')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    // Delete auto-triggered jobs and insert 1 pending job
    sqlx::query("DELETE FROM tmdb_jobs").execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM image_jobs").execute(&pool).await.unwrap();

    sqlx::query(
        "INSERT INTO tmdb_jobs (priority, job_type, show_id, status) VALUES (10, 'show', 'show_404', 0)",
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
