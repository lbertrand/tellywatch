use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::{ShowDetailStore, StorageEngine};
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0033_and_delta_sweep_timestamp_persistence() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0033_test.db");
    let engine = SqliteEngine::new(&db_path);

    // Initialize up to migration 32
    engine
        .initialize_up_to(32)
        .await
        .expect("initialize up to 32");
    let pool = engine.pool().await.expect("pool should be initialized");

    // Before migration 33, catalog_sync_metadata exists without last_delta_sweep_at
    sqlx::query("INSERT INTO catalog_sync_metadata (id, last_synced_at, outcome, total_synced) VALUES (1, '2026-10-01T00:00:00Z', 'Success', 10)")
        .execute(&pool)
        .await
        .unwrap();

    // Now run migration 33
    engine.initialize().await.expect("initialize full up to 33");

    assert!(
        SqliteMigrator::has_migration(33),
        "SqliteMigrator should include migration version 33"
    );

    // 1. Initial last_delta_sweep_at should be None
    let initial_ts = engine.get_last_delta_sweep_at().await.unwrap();
    assert_eq!(initial_ts, None);

    // 2. Set last_delta_sweep_at
    let test_timestamp = "2026-11-14T20:00:00Z";
    engine
        .set_last_delta_sweep_at(test_timestamp)
        .await
        .unwrap();

    // 3. Verify persistence
    let fetched_ts = engine.get_last_delta_sweep_at().await.unwrap();
    assert_eq!(fetched_ts, Some(test_timestamp.to_string()));

    // Verify seeder's total_synced and outcome were preserved
    let row: (String, i64, Option<String>) = sqlx::query_as(
        "SELECT outcome, total_synced, last_delta_sweep_at FROM catalog_sync_metadata WHERE id = 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.0, "Success");
    assert_eq!(row.1, 10);
    assert_eq!(row.2, Some(test_timestamp.to_string()));
}

#[tokio::test]
async fn test_is_show_stale_detection() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("stale_detection_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();
    let pool = engine.pool().await.unwrap();

    // 1. Non-existent show is stale by definition
    let non_existent_stale = engine
        .is_show_stale("non-existent-show", 86400)
        .await
        .unwrap();
    assert!(non_existent_stale);

    // 2. Freshly inserted show_details is NOT stale
    sqlx::query("INSERT INTO shows (id, title) VALUES ('fresh-show', 'Fresh Show')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO show_details (show_id, updated_at) VALUES ('fresh-show', CURRENT_TIMESTAMP)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let fresh_stale = engine.is_show_stale("fresh-show", 86400).await.unwrap();
    assert!(
        !fresh_stale,
        "Show updated seconds ago must not be stale for 24h threshold"
    );

    // 3. Show updated 48 hours ago IS stale
    sqlx::query("INSERT INTO shows (id, title) VALUES ('old-show', 'Old Show')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO show_details (show_id, updated_at) VALUES ('old-show', datetime('now', '-48 hours'))")
        .execute(&pool)
        .await
        .unwrap();

    let old_stale = engine.is_show_stale("old-show", 86400).await.unwrap();
    assert!(
        old_stale,
        "Show updated 48 hours ago MUST be detected as stale for 24h threshold"
    );
}
