use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::StorageEngine;
use tempfile::tempdir;

async fn init_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0017_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");
    (dir, engine)
}

mod when_migration_0017_executes_on_cold_database_boot {
    use super::*;

    #[tokio::test]
    async fn it_creates_show_details_show_videos_and_show_providers_tables_with_expected_columns() {
        let (_dir, engine) = init_test_engine().await;
        let pool = engine.pool().await.expect("pool should be initialized");

        assert!(
            SqliteMigrator::has_migration(17),
            "SqliteMigrator should include migration version 17"
        );
        assert!(
            !SqliteMigrator::has_migration(9999),
            "SqliteMigrator should return false for non-existent migration version"
        );

        let tables: Vec<(String,)> = sqlx::query_as(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name IN ('show_details', 'show_videos', 'show_providers') ORDER BY name",
        )
        .fetch_all(&pool)
        .await
        .expect("query sqlite_master for 0017 tables");

        let table_names: Vec<String> = tables.into_iter().map(|(n,)| n).collect();
        assert_eq!(
            table_names,
            vec![
                "show_details".to_string(),
                "show_providers".to_string(),
                "show_videos".to_string()
            ]
        );

        // Verify show_details columns
        let details_cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as("PRAGMA table_info(show_details)")
                .fetch_all(&pool)
                .await
                .expect("PRAGMA table_info(show_details)");
        let details_col_names: Vec<String> = details_cols.iter().map(|c| c.1.clone()).collect();
        for expected in [
            "show_id",
            "backdrop_url",
            "tagline",
            "status",
            "bbfc_rating",
            "genres",
            "episode_run_time",
            "vote_average",
            "next_episode_to_air",
            "updated_at",
        ] {
            assert!(
                details_col_names.contains(&expected.to_string()),
                "show_details missing expected column {expected}; got {details_col_names:?}"
            );
        }

        // Verify show_videos columns
        let videos_cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as("PRAGMA table_info(show_videos)")
                .fetch_all(&pool)
                .await
                .expect("PRAGMA table_info(show_videos)");
        let videos_col_names: Vec<String> = videos_cols.iter().map(|c| c.1.clone()).collect();
        for expected in ["show_id", "key", "site", "name", "official"] {
            assert!(
                videos_col_names.contains(&expected.to_string()),
                "show_videos missing expected column {expected}; got {videos_col_names:?}"
            );
        }

        // Verify show_providers columns
        let providers_cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as("PRAGMA table_info(show_providers)")
                .fetch_all(&pool)
                .await
                .expect("PRAGMA table_info(show_providers)");
        let providers_col_names: Vec<String> = providers_cols.iter().map(|c| c.1.clone()).collect();
        for expected in [
            "show_id",
            "provider_id",
            "provider_name",
            "icon_slug",
            "url",
        ] {
            assert!(
                providers_col_names.contains(&expected.to_string()),
                "show_providers missing expected column {expected}; got {providers_col_names:?}"
            );
        }
    }

    #[tokio::test]
    async fn it_alters_shows_with_priority_needs_update_and_last_attempted_at_and_creates_pacing_index(
    ) {
        let (_dir, engine) = init_test_engine().await;
        let pool = engine.pool().await.expect("pool should be initialized");

        // cid, name, type, notnull, dflt_value, pk
        let cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as("PRAGMA table_info(shows)")
                .fetch_all(&pool)
                .await
                .expect("PRAGMA table_info(shows)");

        let find_col = |name: &str| {
            cols.iter()
                .find(|c| c.1 == name)
                .unwrap_or_else(|| panic!("shows table missing column {name}"))
        };

        let priority_col = find_col("priority");
        assert_eq!(priority_col.2.to_uppercase(), "INTEGER");
        assert_eq!(priority_col.3, 1, "priority must be NOT NULL");
        assert_eq!(priority_col.4.as_deref(), Some("0"));

        let needs_update_col = find_col("needs_update");
        assert_eq!(needs_update_col.2.to_uppercase(), "INTEGER");
        assert_eq!(needs_update_col.3, 1, "needs_update must be NOT NULL");
        assert_eq!(needs_update_col.4.as_deref(), Some("0"));

        let last_attempted_col = find_col("last_attempted_at");
        assert_eq!(last_attempted_col.2.to_uppercase(), "DATETIME");
        assert_eq!(
            last_attempted_col.3, 0,
            "last_attempted_at must be nullable"
        );

        // Verify composite index idx_shows_priority_pacing on (priority DESC, popularity DESC)
        let idx_info: Vec<(i64, i64, Option<String>, i64)> = sqlx::query_as(
            "SELECT seqno, cid, name, desc FROM pragma_index_xinfo('idx_shows_priority_pacing') WHERE key = 1 ORDER BY seqno",
        )
        .fetch_all(&pool)
        .await
        .expect("pragma_index_xinfo(idx_shows_priority_pacing)");

        assert_eq!(
            idx_info.len(),
            2,
            "idx_shows_priority_pacing must have 2 key columns"
        );
        assert_eq!(idx_info[0].2.as_deref(), Some("priority"));
        assert_eq!(idx_info[0].3, 1, "priority must be indexed DESC");
        assert_eq!(idx_info[1].2.as_deref(), Some("popularity"));
        assert_eq!(idx_info[1].3, 1, "popularity must be indexed DESC");

        // Verify EXPLAIN QUERY PLAN uses idx_shows_priority_pacing without TEMP B-TREE
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
            "EXPLAIN QUERY PLAN SELECT id FROM shows INDEXED BY idx_shows_priority_pacing ORDER BY priority DESC, popularity DESC LIMIT 50",
        )
        .fetch_all(&pool)
        .await
        .expect("explain query plan");
        let plan_summary: String = plan
            .into_iter()
            .map(|p| p.3)
            .collect::<Vec<_>>()
            .join(" | ");
        assert!(
            plan_summary.contains("idx_shows_priority_pacing"),
            "Expected query plan to use idx_shows_priority_pacing, got: {plan_summary}"
        );
        assert!(
            !plan_summary.contains("TEMP B-TREE"),
            "Expected no TEMP B-TREE sort, got: {plan_summary}"
        );

        // Verify default values upon inserting a show
        sqlx::query(
            "INSERT INTO shows (id, title, popularity) VALUES ('show-100', 'Taskmaster', 88.5)",
        )
        .execute(&pool)
        .await
        .expect("insert show with default status columns");

        let (priority, needs_update, last_attempted_at): (i64, i64, Option<String>) =
            sqlx::query_as(
                "SELECT priority, needs_update, last_attempted_at FROM shows WHERE id = 'show-100'",
            )
            .fetch_one(&pool)
            .await
            .expect("query inserted show defaults");

        assert_eq!(priority, 0);
        assert_eq!(needs_update, 0);
        assert_eq!(last_attempted_at, None);
    }

    #[tokio::test]
    async fn it_enforces_foreign_key_cascade_from_shows_to_details_videos_and_providers() {
        let (_dir, engine) = init_test_engine().await;
        let pool = engine.pool().await.expect("pool should be initialized");

        // 1. Inspect PRAGMA foreign_key_list for all three tables
        for (table, pragma_sql) in [
            ("show_details", "PRAGMA foreign_key_list(show_details)"),
            ("show_videos", "PRAGMA foreign_key_list(show_videos)"),
            ("show_providers", "PRAGMA foreign_key_list(show_providers)"),
        ] {
            #[allow(clippy::type_complexity)]
            let fks: Vec<(i64, i64, String, String, String, String, String, String)> =
                sqlx::query_as(pragma_sql)
                    .fetch_all(&pool)
                    .await
                    .expect("PRAGMA foreign_key_list");

            assert!(
                fks.iter()
                    .any(|fk| fk.2 == "shows" && fk.3 == "show_id" && fk.4 == "id" && fk.6 == "CASCADE"),
                "{table} must have foreign key on show_id -> shows(id) ON DELETE CASCADE, got: {fks:?}"
            );
        }

        // 2. Reject orphan insert when parent show does not exist
        let orphan_err = sqlx::query(
            "INSERT INTO show_details (show_id, status) VALUES ('missing-show', 'Ended')",
        )
        .execute(&pool)
        .await;
        assert!(
            orphan_err.is_err(),
            "Inserting show_details for non-existent show_id must fail foreign key check"
        );

        // 3. Insert parent show and child rows in show_details, show_videos, and show_providers
        sqlx::query("INSERT INTO shows (id, title) VALUES ('show-cascade', 'Slow Horses')")
            .execute(&pool)
            .await
            .expect("insert parent show");

        sqlx::query(
            "INSERT INTO show_details (show_id, backdrop_url, tagline, status, bbfc_rating, genres, episode_run_time, vote_average) VALUES ('show-cascade', 'https://image.tmdb.org/t/p/w1280/bg.jpg', 'Spies.', 'Returning Series', '15', '[\"Drama\"]', 45, 8.2)",
        )
        .execute(&pool)
        .await
        .expect("insert show_details");

        sqlx::query(
            "INSERT INTO show_videos (show_id, key, site, name, official) VALUES ('show-cascade', 'yt-key-1', 'YouTube', 'Official Trailer', 1)",
        )
        .execute(&pool)
        .await
        .expect("insert show_videos");

        sqlx::query(
            "INSERT INTO show_providers (show_id, provider_id, provider_name, icon_slug, url) VALUES ('show-cascade', 'apple_tv_plus', 'Apple TV+', 'apple_tv_plus', 'https://tv.apple.com/gb')",
        )
        .execute(&pool)
        .await
        .expect("insert show_providers");

        // 4. Delete parent show and verify all child records cascade-delete
        sqlx::query("DELETE FROM shows WHERE id = 'show-cascade'")
            .execute(&pool)
            .await
            .expect("delete parent show");

        for (table, count_sql) in [
            (
                "show_details",
                "SELECT COUNT(*) FROM show_details WHERE show_id = 'show-cascade'",
            ),
            (
                "show_videos",
                "SELECT COUNT(*) FROM show_videos WHERE show_id = 'show-cascade'",
            ),
            (
                "show_providers",
                "SELECT COUNT(*) FROM show_providers WHERE show_id = 'show-cascade'",
            ),
        ] {
            let (remaining,): (i64,) = sqlx::query_as(count_sql)
                .fetch_one(&pool)
                .await
                .expect("count remaining child rows");
            assert_eq!(
                remaining, 0,
                "Expected ON DELETE CASCADE to remove rows from {table}"
            );
        }

        // 5. Verify SqliteMigrator::run surfaces MigrationError when pool is closed
        pool.close().await;
        let mig_err = SqliteMigrator::run(&pool).await;
        assert!(
            matches!(mig_err, Err(shared::models::EngineError::MigrationError(_))),
            "Expected MigrationError on closed pool, got: {mig_err:?}"
        );

        // 6. Verify SqliteEngine::initialize surfaces DatabaseError when target path is a directory
        let dir_engine = SqliteEngine::new(_dir.path());
        let init_err = dir_engine.initialize().await;
        assert!(
            matches!(init_err, Err(shared::models::EngineError::DatabaseError(_))),
            "Expected DatabaseError when db_path is an existing directory, got: {init_err:?}"
        );
    }
}
