use engine::sqlite::SqliteEngine;

#[tokio::test]
async fn test_migration_0030_backfills_job_queues_and_registers_triggers() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_migration_0030.db");

    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize_up_to(30)
        .await
        .expect("initialize engine up to 30");

    let pool = engine.pool().await.expect("acquire pool");

    // 1. Verify triggers were created
    let triggers: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'trigger' AND name IN ('trg_shows_insert_tmdb_job', 'trg_shows_update_needs_update', 'trg_shows_insert_image_job', 'trg_details_insert_backdrop_job')"
    )
    .fetch_all(&pool)
    .await
    .expect("query triggers");

    assert_eq!(triggers.len(), 4, "All 4 automated queue triggers must be registered");

    // 2. Insert test shows to verify triggers
    sqlx::query(
        r#"
        INSERT INTO shows (id, title, metadata_status, episodes_status, poster_status, poster_url, popularity, needs_update)
        VALUES ('show-trigger-1', 'Trigger Show 1', 0, 0, 0, 'https://image.tmdb.org/t/p/w500/test.jpg', 88.5, 0)
        "#
    )
    .execute(&pool)
    .await
    .expect("insert show-trigger-1");

    // Verify trg_shows_insert_tmdb_job inserted a tmdb_jobs row
    let tmdb_row: Option<(i64, f64, String, String, i64)> = sqlx::query_as(
        "SELECT priority, popularity, job_type, show_id, status FROM tmdb_jobs WHERE show_id = 'show-trigger-1'"
    )
    .fetch_optional(&pool)
    .await
    .expect("query tmdb_jobs for show-trigger-1");

    assert!(tmdb_row.is_some(), "trg_shows_insert_tmdb_job must have created a job");
    let (priority, popularity, job_type, show_id, status) = tmdb_row.unwrap();
    assert_eq!(priority, 1);
    assert_eq!(popularity, 88.5);
    assert_eq!(job_type, "show");
    assert_eq!(show_id, "show-trigger-1");
    assert_eq!(status, 0);

    // Verify trg_shows_insert_image_job inserted an image_jobs row
    let img_row: Option<(i64, String, String, i64)> = sqlx::query_as(
        "SELECT priority, show_id, image_type, status FROM image_jobs WHERE show_id = 'show-trigger-1'"
    )
    .fetch_optional(&pool)
    .await
    .expect("query image_jobs for show-trigger-1");

    assert!(img_row.is_some(), "trg_shows_insert_image_job must have created an image job");
    let (img_prio, img_show_id, img_type, img_status) = img_row.unwrap();
    assert_eq!(img_prio, 1);
    assert_eq!(img_show_id, "show-trigger-1");
    assert_eq!(img_type, "poster");
    assert_eq!(img_status, 0);

    // 3. Test trg_shows_update_needs_update: update needs_update = 1
    sqlx::query("UPDATE shows SET needs_update = 1 WHERE id = 'show-trigger-1'")
        .execute(&pool)
        .await
        .expect("update needs_update");

    let updated_tmdb_row: (i64, i64) = sqlx::query_as(
        "SELECT priority, status FROM tmdb_jobs WHERE show_id = 'show-trigger-1'"
    )
    .fetch_one(&pool)
    .await
    .expect("query updated tmdb_jobs");

    assert_eq!(updated_tmdb_row.0, 10, "Priority must escalate to 10 on needs_update = 1");
    assert_eq!(updated_tmdb_row.1, 0, "Status must be 0 (ready)");
}

#[tokio::test]
async fn test_migration_0030_backfills_pre_existing_shows() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_migration_0030_backfill.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize_up_to(30)
        .await
        .expect("initialize engine up to 30");

    assert!(
        engine::sqlite::SqliteMigrator::has_migration(30),
        "SqliteMigrator should include migration version 30"
    );

    let pool = engine.pool().await.expect("acquire pool");

    // Insert pre-existing shows (with triggers temporarily bypassed by direct queries or inserting matching rows)
    sqlx::query(
        r#"
        INSERT INTO shows (id, title, metadata_status, episodes_status, poster_status, poster_url, popularity, needs_update)
        VALUES 
            ('show-unhydrated', 'Unhydrated', 0, 0, 0, 'https://img/1.jpg', 42.0, 0),
            ('show-delta-stale', 'Delta Stale', 1, 1, 1, 'https://img/2.jpg', 99.0, 1),
            ('show-episodes-missing', 'Episodes Missing', 1, 0, 1, 'https://img/3.jpg', 15.0, 0),
            ('show-unavailable', 'Unavailable', 2, 2, 2, NULL, 5.0, 0)
        "#
    )
    .execute(&pool)
    .await
    .unwrap();

    // Clear tmdb_jobs to simulate backfill execution
    sqlx::query("DELETE FROM tmdb_jobs").execute(&pool).await.unwrap();

    // Re-run migration 0030 backfill statement directly
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO tmdb_jobs (
            priority,
            popularity,
            job_type,
            show_id,
            season_number,
            status,
            scheduled_at
        )
        SELECT 
            CASE 
                WHEN s.needs_update = 1 THEN 10 
                ELSE 1 
            END AS priority,
            COALESCE(s.popularity, 0.0) AS popularity,
            'show' AS job_type,
            s.id AS show_id,
            -1 AS season_number,
            0 AS status,
            CURRENT_TIMESTAMP AS scheduled_at
        FROM shows s
        WHERE (s.metadata_status = 0 OR s.episodes_status = 0 OR s.needs_update = 1)
          AND s.metadata_status != 2
        "#
    )
    .execute(&pool)
    .await
    .unwrap();

    // Check backfilled tmdb_jobs
    let jobs: Vec<(String, i64, f64)> = sqlx::query_as(
        "SELECT show_id, priority, popularity FROM tmdb_jobs ORDER BY priority DESC, popularity DESC"
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(jobs.len(), 3, "Expected 3 backfilled jobs, unavailable must be excluded");
    assert_eq!(jobs[0].0, "show-delta-stale");
    assert_eq!(jobs[0].1, 10);
    assert_eq!(jobs[0].2, 99.0);

    assert_eq!(jobs[1].0, "show-unhydrated");
    assert_eq!(jobs[1].1, 1);
    assert_eq!(jobs[1].2, 42.0);

    assert_eq!(jobs[2].0, "show-episodes-missing");
    assert_eq!(jobs[2].1, 1);
    assert_eq!(jobs[2].2, 15.0);
}
