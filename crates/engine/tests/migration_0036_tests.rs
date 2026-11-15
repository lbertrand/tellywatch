use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::{QueueStore, StorageEngine};
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0036_optimizes_tmdb_jobs_queue_indexes() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0036_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");

    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 36
    assert!(
        SqliteMigrator::has_migration(36),
        "SqliteMigrator should include migration version 36"
    );

    // 2. Verify legacy idx_tmdb_jobs_queue index is dropped
    let legacy_idx: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_tmdb_jobs_queue'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        legacy_idx.is_none(),
        "idx_tmdb_jobs_queue must be dropped in migration 36"
    );

    // 3. Verify idx_tmdb_jobs_pending_claim and idx_tmdb_jobs_expired_leases exist
    let pending_idx: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_tmdb_jobs_pending_claim'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        pending_idx.is_some(),
        "idx_tmdb_jobs_pending_claim must exist"
    );

    let expired_idx: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_tmdb_jobs_expired_leases'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        expired_idx.is_some(),
        "idx_tmdb_jobs_expired_leases must exist"
    );

    // 4. Verify claim and expired lease recovery functionality
    engine
        .push_tmdb_job("show", "show-expired-recovery", -1, 50, 100.0)
        .await
        .unwrap();

    let claimed = engine.claim_tmdb_jobs(1, 1).await.unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].show_id, "show-expired-recovery");

    // Manually expire the lease in the past
    sqlx::query("UPDATE tmdb_jobs SET locked_until = datetime('now', '-5 seconds') WHERE show_id = 'show-expired-recovery'")
        .execute(&pool)
        .await
        .unwrap();

    // Next claim should automatically recover and claim it
    let recovered = engine.claim_tmdb_jobs(1, 60).await.unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].show_id, "show-expired-recovery");
    assert_eq!(recovered[0].attempts, 2);
}
