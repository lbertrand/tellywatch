use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::StorageEngine;
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0032_queues_unhydrated_shows() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0032_test.db");
    let engine = SqliteEngine::new(&db_path);

    // Initialize up to migration 31
    engine
        .initialize_up_to(31)
        .await
        .expect("initialize up to 31");
    let pool = engine.pool().await.expect("pool should be initialized");

    // Insert an unhydrated show without show_details
    sqlx::query("INSERT INTO shows (id, title, popularity) VALUES ('unhydrated-show-1', 'Unhydrated Show 1', 50.0)")
        .execute(&pool)
        .await
        .unwrap();

    // Insert a show that already has show_details
    sqlx::query("INSERT INTO shows (id, title, popularity) VALUES ('hydrated-show-2', 'Hydrated Show 2', 40.0)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO show_details (show_id) VALUES ('hydrated-show-2')")
        .execute(&pool)
        .await
        .unwrap();

    // Clear any trigger-generated jobs in tmdb_jobs
    sqlx::query("DELETE FROM tmdb_jobs")
        .execute(&pool)
        .await
        .unwrap();

    // Now run migration 32
    engine.initialize().await.expect("initialize full up to 32");

    assert!(
        SqliteMigrator::has_migration(32),
        "SqliteMigrator should include migration version 32"
    );

    // Verify unhydrated-show-1 was queued, while hydrated-show-2 was not
    let queued_jobs: Vec<(String, i32)> =
        sqlx::query_as("SELECT show_id, priority FROM tmdb_jobs ORDER BY show_id ASC")
            .fetch_all(&pool)
            .await
            .unwrap();

    assert_eq!(
        queued_jobs.len(),
        1,
        "Only unhydrated show should be queued"
    );
    assert_eq!(queued_jobs[0].0, "unhydrated-show-1");
    assert_eq!(queued_jobs[0].1, 1, "Priority should be 1");
}
