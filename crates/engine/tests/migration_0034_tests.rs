use engine::sqlite::{SqliteEngine, SqliteMigrator};
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0034_drops_image_insert_triggers() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0034_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize_up_to(34)
        .await
        .expect("initialize SqliteEngine up to 34");

    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 34
    assert!(
        SqliteMigrator::has_migration(34),
        "SqliteMigrator should include migration version 34"
    );

    // 2. Verify image insert triggers are dropped
    let image_triggers: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'trigger' AND name IN ('trg_shows_insert_image_job', 'trg_details_insert_backdrop_job')"
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        image_triggers.is_empty(),
        "Premature image insert triggers must be dropped in migration 34"
    );

    // 3. Verify show insert trigger trg_shows_insert_tmdb_job still exists
    let tmdb_trigger: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'trigger' AND name = 'trg_shows_insert_tmdb_job'"
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        tmdb_trigger.is_some(),
        "trg_shows_insert_tmdb_job must remain intact"
    );

    // 4. Verify inserting a show enqueues tmdb_job but DOES NOT enqueue image_job
    sqlx::query(
        "INSERT INTO shows (id, title, popularity, poster_url) VALUES ('test-m34', 'Test Show M34', 92.0, 'https://image.tmdb.org/t/p/w500/m34.jpg')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let tmdb_job: (String, i64) =
        sqlx::query_as("SELECT job_type, priority FROM tmdb_jobs WHERE show_id = 'test-m34'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tmdb_job.0, "show");
    assert_eq!(tmdb_job.1, 1);

    let img_job: Option<(String,)> =
        sqlx::query_as("SELECT image_type FROM image_jobs WHERE show_id = 'test-m34'")
            .fetch_optional(&pool)
            .await
            .unwrap();
    assert!(
        img_job.is_none(),
        "No image job should be created on show insert"
    );
}
