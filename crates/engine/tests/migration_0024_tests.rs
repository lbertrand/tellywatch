use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::{ShowDetailStore, StorageEngine};
use tempfile::tempdir;

async fn init_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0024_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");
    (dir, engine)
}

#[tokio::test]
async fn test_migration_0024_registered_and_cleans_up_unavailable_needs_update() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 24
    assert!(
        SqliteMigrator::has_migration(24),
        "SqliteMigrator should include migration version 24"
    );

    // 2. Insert test shows with varying metadata_status and needs_update
    sqlx::query(
        r#"
        INSERT INTO shows (id, title, metadata_status, episodes_status, needs_update, priority, popularity)
        VALUES
            ('show-unavail-stale', 'Unavailable Stale Show', 2, 2, 1, 0, 50.0),
            ('show-detailed-stale', 'Detailed Stale Show', 1, 1, 1, 0, 40.0),
            ('show-pending-stale', 'Pending Stale Show', 0, 0, 1, 0, 30.0)
        "#,
    )
    .execute(&pool)
    .await
    .expect("seed shows");

    // 3. Re-run migration 0024 logic directly to test cleanup on pre-existing rows
    sqlx::query("UPDATE shows SET needs_update = 0 WHERE metadata_status = 2 AND needs_update = 1")
        .execute(&pool)
        .await
        .expect("run migration 0024 update");

    let rows: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT id, metadata_status, needs_update FROM shows WHERE id IN ('show-unavail-stale', 'show-detailed-stale', 'show-pending-stale') ORDER BY popularity DESC"
    )
    .fetch_all(&pool)
    .await
    .expect("query shows");

    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0],
        ("show-unavail-stale".to_string(), 2, 0),
        "Unavailable show must have needs_update = 0"
    );
    assert_eq!(
        rows[1],
        ("show-detailed-stale".to_string(), 1, 1),
        "Detailed show preserves needs_update = 1"
    );
    assert_eq!(
        rows[2],
        ("show-pending-stale".to_string(), 0, 1),
        "Pending show preserves needs_update = 1"
    );

    // 4. Verify get_shows_needing_update excludes unavailable shows
    let needing = engine
        .get_shows_needing_update(10)
        .await
        .expect("get_shows_needing_update");
    assert!(!needing.contains(&"show-unavail-stale".to_string()));
    assert!(needing.contains(&"show-detailed-stale".to_string()));
    assert!(needing.contains(&"show-pending-stale".to_string()));

    // 5. Verify mark_show_unavailable sets needs_update = 0
    engine
        .mark_show_unavailable("show-detailed-stale")
        .await
        .expect("mark_show_unavailable");
    let after_unavail: (i64, i64) = sqlx::query_as(
        "SELECT metadata_status, needs_update FROM shows WHERE id = 'show-detailed-stale'",
    )
    .fetch_one(&pool)
    .await
    .expect("query show after unavail");
    assert_eq!(
        after_unavail,
        (2, 0),
        "mark_show_unavailable must set metadata_status = 2 and needs_update = 0"
    );
}
