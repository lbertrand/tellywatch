use engine::sqlite::{SqliteEngine, SqliteMigrator};
use tempfile::tempdir;

#[tokio::test]
async fn test_migration_0031_drops_legacy_columns_and_pacing_indexes() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0031_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize_up_to(31)
        .await
        .expect("initialize SqliteEngine up to 31");

    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 31
    assert!(
        SqliteMigrator::has_migration(31),
        "SqliteMigrator should include migration version 31"
    );

    // 2. Verify shows table columns: legacy status columns are dropped
    let pragma_shows: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(shows)")
            .fetch_all(&pool)
            .await
            .unwrap();

    let show_cols: Vec<String> = pragma_shows.into_iter().map(|col| col.1).collect();
    assert!(!show_cols.contains(&"metadata_status".to_string()));
    assert!(!show_cols.contains(&"episodes_status".to_string()));
    assert!(!show_cols.contains(&"poster_status".to_string()));
    assert!(!show_cols.contains(&"needs_update".to_string()));
    assert!(!show_cols.contains(&"priority".to_string()));
    assert!(!show_cols.contains(&"last_attempted_at".to_string()));

    // 3. Verify show_details table: backdrop_status dropped
    let pragma_details: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(show_details)")
            .fetch_all(&pool)
            .await
            .unwrap();

    let detail_cols: Vec<String> = pragma_details.into_iter().map(|col| col.1).collect();
    assert!(!detail_cols.contains(&"backdrop_status".to_string()));

    // 4. Verify pacing indexes dropped
    let dropped_indexes = [
        "idx_shows_metadata_status",
        "idx_shows_poster_status",
        "idx_shows_episodes_pacing",
        "idx_shows_needs_update",
        "idx_shows_priority_pacing",
        "idx_show_details_backdrop_pacing",
    ];

    for idx_name in dropped_indexes {
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT name FROM sqlite_master WHERE type = 'index' AND name = ?")
                .bind(idx_name)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(rows.is_empty(), "index {idx_name} must be dropped");
    }

    // 5. Verify trigger fires on show insert to enqueue tmdb_job and image_job
    sqlx::query(
        "INSERT INTO shows (id, title, popularity, poster_url) VALUES ('test-m31', 'Test Show M31', 88.5, 'https://image.tmdb.org/t/p/w500/m31.jpg')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let tmdb_job: (String, i64) =
        sqlx::query_as("SELECT job_type, priority FROM tmdb_jobs WHERE show_id = 'test-m31'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tmdb_job.0, "show");
    assert_eq!(tmdb_job.1, 1);

    let img_job: (String, String) =
        sqlx::query_as("SELECT image_type, image_url FROM image_jobs WHERE show_id = 'test-m31'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(img_job.0, "poster");
    assert_eq!(img_job.1, "https://image.tmdb.org/t/p/w500/m31.jpg");
}
