use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::StorageEngine;
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0035_drops_image_jobs_table() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0035_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");

    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 35
    assert!(
        SqliteMigrator::has_migration(35),
        "SqliteMigrator should include migration version 35"
    );

    // 2. Verify image_jobs table does not exist
    let image_jobs_table: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'image_jobs'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        image_jobs_table.is_none(),
        "image_jobs table must be dropped in migration 35"
    );

    // 3. Verify tmdb_jobs still exists and functions
    let tmdb_jobs_table: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'tmdb_jobs'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        tmdb_jobs_table.is_some(),
        "tmdb_jobs table must remain active"
    );
}
