use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::StorageEngine;
use tempfile::tempdir;

async fn init_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0023_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");
    (dir, engine)
}

#[tokio::test]
async fn test_migration_0023_indexes_exist_and_accelerate_queries() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 23
    assert!(
        SqliteMigrator::has_migration(23),
        "SqliteMigrator should include migration version 23"
    );

    // 2. Verify all new indexes exist in sqlite_master
    let index_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN (
            'idx_episodes_air_date',
            'idx_episodes_premieres',
            'idx_schedule_items_air_date',
            'idx_schedule_items_season_episode',
            'idx_schedule_items_show_id',
            'idx_shows_lower_trimmed_title'
        )",
    )
    .fetch_all(&pool)
    .await
    .expect("query sqlite_master for migration 0023 indexes");

    let index_names: Vec<String> = index_rows.into_iter().map(|(n,)| n).collect();
    assert!(index_names.contains(&"idx_episodes_air_date".to_string()));
    assert!(index_names.contains(&"idx_episodes_premieres".to_string()));
    assert!(index_names.contains(&"idx_schedule_items_air_date".to_string()));
    assert!(index_names.contains(&"idx_schedule_items_season_episode".to_string()));
    assert!(index_names.contains(&"idx_schedule_items_show_id".to_string()));
    assert!(index_names.contains(&"idx_shows_lower_trimmed_title".to_string()));

    // 3. Verify EXPLAIN QUERY PLAN uses idx_episodes_air_date
    let explain_episodes: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT rowid FROM episodes WHERE air_date >= '2026-11-09' AND air_date <= '2026-11-23'",
    )
    .fetch_all(&pool)
    .await
    .expect("explain query plan episodes air_date");

    assert!(
        explain_episodes
            .iter()
            .any(|r| r.3.contains("idx_episodes_air_date")),
        "Episodes range query should use idx_episodes_air_date, plan: {explain_episodes:?}"
    );

    // 4. Verify EXPLAIN QUERY PLAN uses idx_episodes_premieres
    let explain_premieres: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT rowid FROM episodes WHERE season_number = 1 AND episode_number = 1 AND air_date >= '2026-11-09' AND air_date <= '2026-12-09'",
    )
    .fetch_all(&pool)
    .await
    .expect("explain query plan episodes premieres");

    assert!(
        explain_premieres
            .iter()
            .any(|r| r.3.contains("idx_episodes_premieres")),
        "Premieres query should use idx_episodes_premieres, plan: {explain_premieres:?}"
    );

    // 5. Verify EXPLAIN QUERY PLAN uses idx_schedule_items_season_episode
    let explain_schedule: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT id FROM schedule_items WHERE season_number = 1 AND episode_number = 1",
    )
    .fetch_all(&pool)
    .await
    .expect("explain query plan schedule_items season episode");

    assert!(
        explain_schedule.iter().any(|r| r.3.contains("idx_schedule_items_season_episode")),
        "Schedule items query should use idx_schedule_items_season_episode, plan: {explain_schedule:?}"
    );
}
