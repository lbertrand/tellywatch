use engine::sqlite::SqliteEngine;
use engine::traits::{QueueStore, StorageEngine};
use tempfile::tempdir;

async fn init_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("queue_store_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");
    (dir, engine)
}

#[tokio::test]
async fn test_tmdb_jobs_deduplication_and_priority_escalation() {
    let (_dir, engine) = init_test_engine().await;

    // Push initial low-priority background job
    engine
        .push_tmdb_job("show", "show-1", -1, 1, 10.5)
        .await
        .expect("push initial job");

    let stats = engine.get_queue_stats().await.expect("get stats");
    assert_eq!(stats.tmdb_pending, 1);

    // Push same job with high-priority user click priority (100)
    engine
        .push_tmdb_job("show", "show-1", -1, 100, 10.5)
        .await
        .expect("escalate job priority");

    let stats_after = engine.get_queue_stats().await.expect("get stats");
    assert_eq!(
        stats_after.tmdb_pending, 1,
        "Should deduplicate and not insert second row"
    );

    // Claim and verify escalated priority
    let claimed = engine
        .claim_tmdb_jobs(1, 60)
        .await
        .expect("claim tmdb jobs");
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].show_id, "show-1");
    assert_eq!(claimed[0].priority, 100);
    assert_eq!(claimed[0].status, 1);
    assert_eq!(claimed[0].attempts, 1);
}

#[tokio::test]
async fn test_tmdb_jobs_ordering_user_click_ahead_of_popular_background() {
    let (_dir, engine) = init_test_engine().await;

    // 1. Obscure show, but user just clicked it (priority 100, popularity 1.0)
    engine
        .push_tmdb_job("show", "obscure-clicked", -1, 100, 1.0)
        .await
        .unwrap();

    // 2. High-popularity background sweep show (priority 1, popularity 500.0)
    engine
        .push_tmdb_job("show", "blockbuster-bg", -1, 1, 500.0)
        .await
        .unwrap();

    // 3. Delta show (priority 10, popularity 50.0)
    engine
        .push_tmdb_job("show", "delta-show", -1, 10, 50.0)
        .await
        .unwrap();

    // 4. Low-popularity background show (priority 1, popularity 5.0)
    engine
        .push_tmdb_job("show", "low-bg", -1, 1, 5.0)
        .await
        .unwrap();

    // Claim all jobs
    let claimed = engine.claim_tmdb_jobs(4, 60).await.unwrap();
    assert_eq!(claimed.len(), 4);

    // Order MUST be:
    // 1: obscure-clicked (priority 100)
    // 2: delta-show (priority 10)
    // 3: blockbuster-bg (priority 1, popularity 500)
    // 4: low-bg (priority 1, popularity 5)
    assert_eq!(claimed[0].show_id, "obscure-clicked");
    assert_eq!(claimed[1].show_id, "delta-show");
    assert_eq!(claimed[2].show_id, "blockbuster-bg");
    assert_eq!(claimed[3].show_id, "low-bg");
}

#[tokio::test]
async fn test_tmdb_job_lifecycle_complete_and_failure_reschedule() {
    let (_dir, engine) = init_test_engine().await;

    engine
        .push_tmdb_job("season", "show-99", 1, 10, 20.0)
        .await
        .unwrap();

    assert!(engine.is_show_pending_hydration("show-99").await.unwrap());

    // Claim job
    let claimed = engine.claim_tmdb_jobs(1, 60).await.unwrap();
    let job_id = claimed[0].id;

    // While in progress, still pending hydration
    assert!(engine.is_show_pending_hydration("show-99").await.unwrap());

    // Fail with retry backoff
    engine
        .fail_tmdb_job(job_id, Some(30))
        .await
        .expect("fail with retry");

    // Immediately claiming should yield 0 because scheduled_at is +30s in future
    let retry_claim = engine.claim_tmdb_jobs(1, 60).await.unwrap();
    assert!(
        retry_claim.is_empty(),
        "Should not claim before scheduled_at"
    );

    // Complete job
    engine.complete_tmdb_job(job_id).await.unwrap();

    // After completion, is_show_pending_hydration must be false
    assert!(!engine.is_show_pending_hydration("show-99").await.unwrap());
}
