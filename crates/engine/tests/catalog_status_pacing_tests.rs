use engine::sqlite::SqliteEngine;
use engine::traits::{
    CatalogStore, StorageEngine,
};

async fn init_engine(dir: &tempfile::TempDir) -> SqliteEngine {
    let engine = SqliteEngine::new(dir.path().join("status_pacing.db"));
    engine.initialize().await.expect("initialize engine");
    engine
}

mod when_applying_migration_0012 {
    use super::*;

    #[tokio::test]
    async fn test_columns_are_renamed_and_composite_indexes_exist() {
        let dir = tempfile::tempdir().unwrap();
        let engine = SqliteEngine::new(dir.path().join("status_pacing_m12.db"));
        engine.initialize_up_to(12).await.expect("initialize engine up to 12");
        let pool = engine.pool().await.unwrap();

        let cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as("PRAGMA table_info(shows)")
                .fetch_all(&pool)
                .await
                .unwrap();
        let names: Vec<String> = cols.into_iter().map(|c| c.1).collect();
        assert!(names.contains(&"metadata_status".to_string()));
        assert!(names.contains(&"poster_status".to_string()));
        assert!(!names.contains(&"metadata_cached".to_string()));
        assert!(!names.contains(&"poster_cached".to_string()));

        for (index, column) in [
            ("idx_shows_metadata_status", "metadata_status"),
            ("idx_shows_poster_status", "poster_status"),
        ] {
            let info: Vec<(i64, i64, Option<String>)> =
                sqlx::query_as("SELECT seqno, cid, name FROM pragma_index_info(?) ORDER BY seqno")
                    .bind(index)
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            let cols: Vec<Option<String>> = info.into_iter().map(|i| i.2).collect();
            assert_eq!(
                cols,
                vec![Some(column.to_string()), Some("popularity".to_string())],
                "{index} must be composite"
            );
        }
        let legacy: Vec<(String,)> = sqlx::query_as(
            "SELECT name FROM sqlite_master WHERE name IN ('idx_shows_metadata_cached','idx_shows_poster_cached')",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(legacy.is_empty(), "legacy indexes must be dropped");
    }

    #[tokio::test]
    async fn test_status_updates_do_not_fire_fts_update_trigger() {
        let dir = tempfile::tempdir().unwrap();
        let engine = init_engine(&dir).await;
        let pool = engine.pool().await.unwrap();
        let (sql,): (String,) =
            sqlx::query_as("SELECT sql FROM sqlite_master WHERE name = 'shows_au'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(
            sql.contains("UPDATE OF title, overview ON shows")
                || sql.contains("UPDATE OF title, original_title, overview ON shows"),
            "{sql}"
        );
    }
}

mod when_querying_missing_metadata {
    use super::*;

    #[tokio::test]
    async fn test_pacing_query_uses_composite_index_without_temp_btree() {
        let dir = tempfile::tempdir().unwrap();
        let engine = SqliteEngine::new(dir.path().join("status_pacing_q.db"));
        engine.initialize_up_to(12).await.expect("initialize engine up to 12");
        let pool = engine.pool().await.unwrap();

        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
            "EXPLAIN QUERY PLAN SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id FROM shows WHERE metadata_status = 0 ORDER BY popularity DESC, rowid ASC LIMIT 200",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let details: Vec<String> = plan.into_iter().map(|p| p.3).collect();
        let joined = details.join(" | ");
        assert!(joined.contains("idx_shows_metadata_status"), "{joined}");
        assert!(!joined.contains("TEMP B-TREE"), "{joined}");

        let poster_plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
            "EXPLAIN QUERY PLAN SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id FROM shows WHERE poster_status = 0 AND (poster_url LIKE 'https://%' OR poster_url LIKE 'http://%') ORDER BY popularity DESC, rowid ASC LIMIT 200",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let poster_details: Vec<String> = poster_plan.into_iter().map(|p| p.3).collect();
        let poster_joined = poster_details.join(" | ");
        assert!(
            poster_joined.contains("idx_shows_poster_status"),
            "{poster_joined}"
        );
        assert!(!poster_joined.contains("TEMP B-TREE"), "{poster_joined}");
    }
}

mod when_mapping_poster_status {
    use super::*;

    async fn poster_for(url: Option<&str>) -> Option<String> {
        let dir = tempfile::tempdir().unwrap();
        let engine = init_engine(&dir).await;
        let pool = engine.pool().await.unwrap();
        sqlx::query("INSERT INTO shows (id, title, poster_url) VALUES ('s1','S',?)")
            .bind(url)
            .execute(&pool)
            .await
            .unwrap();
        engine
            .get_show_by_id("s1")
            .await
            .unwrap()
            .unwrap()
            .poster_url
    }

    const REMOTE: &str = "https://image.tmdb.org/t/p/w500/test.jpg";

    #[tokio::test]
    async fn test_none_url_resolves_to_none() {
        assert_eq!(poster_for(Some("none")).await, None);
        assert_eq!(poster_for(None).await, None);
    }

    #[tokio::test]
    async fn test_remote_url_resolves_to_direct_cdn_url() {
        assert_eq!(
            poster_for(Some(REMOTE)).await,
            Some(REMOTE.to_string())
        );
    }

    #[tokio::test]
    async fn test_relative_path_resolves_to_direct_cdn_url() {
        assert_eq!(
            poster_for(Some("/local/img.jpg")).await,
            Some("https://image.tmdb.org/t/p/w500/local/img.jpg".to_string())
        );
    }
}

mod when_no_poster_is_reported_through_the_domain_api {
    use super::*;

    #[tokio::test]
    async fn test_unavailable_status_persists_and_resolves_to_none() {
        let dir = tempfile::tempdir().unwrap();
        let engine = init_engine(&dir).await;
        let pool = engine.pool().await.unwrap();
        sqlx::query("INSERT INTO shows (id, title, poster_url) VALUES ('s1','S', 'none')")
            .execute(&pool)
            .await
            .unwrap();

        let show = engine.get_show_by_id("s1").await.unwrap().unwrap();
        assert_eq!(show.poster_url, None);
    }
}
