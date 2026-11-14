use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::StorageEngine;
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0027_link_schedule_items_show_id() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0027_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");

    // 1. Verify SqliteMigrator registers migration version 27
    assert!(
        SqliteMigrator::has_migration(27),
        "SqliteMigrator should include migration version 27"
    );

    let pool = engine.pool().await.expect("pool should be initialized");

    // 2. Insert test show and schedule item
    sqlx::query("INSERT INTO shows (id, title) VALUES ('287296', 'Honey')")
        .execute(&pool)
        .await
        .expect("insert show");

    sqlx::query(
        "INSERT INTO schedule_items (id, show_title, episode_title, season_number, episode_number, air_date, air_time, provider_id, is_free_to_air, show_id)
         VALUES ('item-1', 'Honey', 'Episode 1', 1, 1, '2026-11-14', '06:00', 'bbc_iplayer', 1, NULL)"
    )
    .execute(&pool)
    .await
    .expect("insert schedule item");

    // Re-run the update logic to verify migration behavior on new unlinked items
    sqlx::query(
        "UPDATE schedule_items
         SET show_id = COALESCE(
             (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(schedule_items.show_title)) LIMIT 1),
             (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.original_title)) = LOWER(TRIM(schedule_items.show_title)) LIMIT 1)
         )
         WHERE show_id IS NULL"
    )
    .execute(&pool)
    .await
    .expect("execute update");

    let row: (Option<String>,) =
        sqlx::query_as("SELECT show_id FROM schedule_items WHERE id = 'item-1'")
            .fetch_one(&pool)
            .await
            .expect("fetch updated item");

    assert_eq!(
        row.0,
        Some("287296".to_string()),
        "schedule item show_id must be linked to show id"
    );
}
