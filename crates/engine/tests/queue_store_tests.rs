use engine::sqlite::SqliteEngine;
use engine::traits::{QueueStore, SeasonProviderRecord, StorageEngine};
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
        .push_tmdb_job("sync_show", "show-1", -1, 1, 10.5)
        .await
        .expect("push initial job");

    let stats = engine.get_queue_stats().await.expect("get stats");
    assert_eq!(stats.tmdb_pending, 1);

    // Push same job with fast-lane user click priority (100)
    engine
        .push_tmdb_job("sync_show", "show-1", -1, 100, 10.5)
        .await
        .expect("escalate job priority");

    let stats_after = engine.get_queue_stats().await.expect("get stats");
    assert_eq!(stats_after.tmdb_pending, 1, "Should deduplicate and not insert second row");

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
        .push_tmdb_job("sync_show", "obscure-clicked", -1, 100, 1.0)
        .await
        .unwrap();

    // 2. High-popularity background sweep show (priority 1, popularity 500.0)
    engine
        .push_tmdb_job("sync_show", "blockbuster-bg", -1, 1, 500.0)
        .await
        .unwrap();

    // 3. Delta show (priority 10, popularity 50.0)
    engine
        .push_tmdb_job("sync_show", "delta-show", -1, 10, 50.0)
        .await
        .unwrap();

    // 4. Low-popularity background show (priority 1, popularity 5.0)
    engine
        .push_tmdb_job("sync_show", "low-bg", -1, 1, 5.0)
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
        .push_tmdb_job("sync_season", "show-99", 1, 10, 20.0)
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
    assert!(retry_claim.is_empty(), "Should not claim before scheduled_at");

    // Complete job
    engine.complete_tmdb_job(job_id).await.unwrap();

    // After completion, is_show_pending_hydration must be false
    assert!(!engine.is_show_pending_hydration("show-99").await.unwrap());
}

#[tokio::test]
async fn test_image_jobs_lifecycle() {
    let (_dir, engine) = init_test_engine().await;

    // Push poster and backdrop
    engine
        .push_image_job("show-img", "poster", "https://image.tmdb.org/poster.jpg", 10)
        .await
        .unwrap();
    engine
        .push_image_job("show-img", "backdrop", "https://image.tmdb.org/backdrop.jpg", 5)
        .await
        .unwrap();

    // Deduplicate duplicate poster push
    engine
        .push_image_job("show-img", "poster", "https://image.tmdb.org/poster.jpg", 100)
        .await
        .unwrap();

    let stats = engine.get_queue_stats().await.unwrap();
    assert_eq!(stats.image_pending, 2);

    // Claim: poster should come first due to priority 100
    let claimed = engine.claim_image_jobs(2, 60).await.unwrap();
    assert_eq!(claimed.len(), 2);
    assert_eq!(claimed[0].image_type, "poster");
    assert_eq!(claimed[0].priority, 100);
    assert_eq!(claimed[1].image_type, "backdrop");

    // Complete poster
    engine.complete_image_job(claimed[0].id).await.unwrap();

    let stats_after = engine.get_queue_stats().await.unwrap();
    assert_eq!(stats_after.image_pending, 0);
    assert_eq!(stats_after.image_in_progress, 1);
}

#[tokio::test]
async fn test_season_providers_insert_and_retrieve() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.unwrap();

    // Insert dummy show and provider for FK constraints
    sqlx::query("INSERT INTO shows (id, title) VALUES ('show-s-prov', 'Test Show')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('sky_tv', 'Sky TV', 'subscription')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES ('now_tv', 'NOW', 'subscription')")
        .execute(&pool)
        .await
        .unwrap();

    let providers = vec![
        SeasonProviderRecord {
            show_id: "show-s-prov".to_string(),
            season_number: 4,
            provider_id: "sky_tv".to_string(),
            provider_name: "Sky TV".to_string(),
            url: "https://sky.com/watch".to_string(),
            region: "GB".to_string(),
        },
        SeasonProviderRecord {
            show_id: "show-s-prov".to_string(),
            season_number: 4,
            provider_id: "now_tv".to_string(),
            provider_name: "NOW".to_string(),
            url: "https://nowtv.com/watch".to_string(),
            region: "GB".to_string(),
        },
    ];

    engine.insert_season_providers(&providers).await.unwrap();

    let fetched_s4 = engine.get_season_providers("show-s-prov", 4).await.unwrap();
    assert_eq!(fetched_s4.len(), 2);
    assert_eq!(fetched_s4[0].provider_id, "now_tv");
    assert_eq!(fetched_s4[1].provider_id, "sky_tv");

    // Season 5 should be empty
    let fetched_s5 = engine.get_season_providers("show-s-prov", 5).await.unwrap();
    assert!(fetched_s5.is_empty());
}
