use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::StorageEngine;
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0028_index_shows_lower_trimmed_original_title() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0028_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");

    // 1. Verify SqliteMigrator registers migration version 28
    assert!(
        SqliteMigrator::has_migration(28),
        "SqliteMigrator should include migration version 28"
    );

    let pool = engine.pool().await.expect("pool should be initialized");

    // 2. Verify idx_shows_lower_trimmed_orig_title exists in SQLite
    let index_row: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_shows_lower_trimmed_orig_title'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for index");

    assert_eq!(
        index_row.map(|(n,)| n),
        Some("idx_shows_lower_trimmed_orig_title".to_string()),
        "idx_shows_lower_trimmed_orig_title index must exist after migration 0028"
    );

    // 3. Verify EXPLAIN QUERY PLAN uses multi-index OR for dual-title lookups
    let plan_rows: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT id FROM shows WHERE LOWER(TRIM(title)) = 'test' OR LOWER(TRIM(original_title)) = 'test' LIMIT 1"
    )
    .fetch_all(&pool)
    .await
    .expect("explain query plan");

    let uses_multi_index_or = plan_rows.iter().any(|r| r.3.contains("MULTI-INDEX OR"));
    assert!(
        uses_multi_index_or,
        "Query must use MULTI-INDEX OR with idx_shows_lower_trimmed_orig_title, got: {plan_rows:?}"
    );
}
