use engine::sqlite::{SqliteEngine, SqliteMigrator};
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0029_create_job_queues_and_season_providers() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0029_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize_up_to(29)
        .await
        .expect("initialize up to 29");

    // 1. Verify SqliteMigrator registers migration version 29
    assert!(
        SqliteMigrator::has_migration(29),
        "SqliteMigrator should include migration version 29"
    );

    let pool = engine.pool().await.expect("pool should be initialized");

    // 2. Verify tmdb_jobs table and indexes exist
    let tmdb_jobs_table: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'tmdb_jobs'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for tmdb_jobs");
    assert_eq!(tmdb_jobs_table.map(|(n,)| n), Some("tmdb_jobs".to_string()));

    let tmdb_queue_idx: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_tmdb_jobs_queue'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for idx_tmdb_jobs_queue");
    assert_eq!(
        tmdb_queue_idx.map(|(n,)| n),
        Some("idx_tmdb_jobs_queue".to_string())
    );

    // 3. Verify image_jobs table and indexes exist
    let image_jobs_table: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'image_jobs'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for image_jobs");
    assert_eq!(
        image_jobs_table.map(|(n,)| n),
        Some("image_jobs".to_string())
    );

    let image_queue_idx: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_image_jobs_queue'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for idx_image_jobs_queue");
    assert_eq!(
        image_queue_idx.map(|(n,)| n),
        Some("idx_image_jobs_queue".to_string())
    );

    // 4. Verify season_providers table and indexes exist
    let season_providers_table: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'season_providers'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for season_providers");
    assert_eq!(
        season_providers_table.map(|(n,)| n),
        Some("season_providers".to_string())
    );

    let season_providers_idx: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_season_providers_show_season'",
    )
    .fetch_optional(&pool)
    .await
    .expect("query sqlite_master for idx_season_providers_show_season");
    assert_eq!(
        season_providers_idx.map(|(n,)| n),
        Some("idx_season_providers_show_season".to_string())
    );
}
