use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::StorageEngine;
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0026_covering_index_registered_and_applied() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0026_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");

    // 1. Verify SqliteMigrator registers migration version 26
    assert!(
        SqliteMigrator::has_migration(26),
        "SqliteMigrator should include migration version 26"
    );

    let pool = engine.pool().await.expect("pool should be initialized");

    // 2. Verify idx_shows_id_titles exists in SQLite
    let index_row: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_shows_id_titles'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for index");

    assert_eq!(
        index_row.map(|(n,)| n),
        Some("idx_shows_id_titles".to_string()),
        "idx_shows_id_titles index must exist after migration 0026"
    );

    // 3. Verify EXPLAIN QUERY PLAN uses covering index for delta-diffing query
    let plan_rows: Vec<(i64, i64, i64, String)> =
        sqlx::query_as("EXPLAIN QUERY PLAN SELECT id, COALESCE(original_title, title) FROM shows")
            .fetch_all(&pool)
            .await
            .expect("explain query plan");

    let uses_covering_index = plan_rows
        .iter()
        .any(|r| r.3.contains("COVERING INDEX idx_shows_id_titles"));
    assert!(
        uses_covering_index,
        "Query must use covering index idx_shows_id_titles, got: {plan_rows:?}"
    );
}
