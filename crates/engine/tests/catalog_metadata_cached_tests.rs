use engine::sqlite::SqliteEngine;
use engine::traits::{CatalogStore, StorageEngine};
use shared::models::ShowSearchResult;
use std::time::Instant;

#[tokio::test]
async fn test_migration_0011_schema_and_indexes() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_migration_0011.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let pool = engine.pool().await.expect("Pool must be available");

    // Check shows table columns: metadata_cached, imdb_id, tvdb_id
    let pragma_shows: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(shows)")
            .fetch_all(&pool)
            .await
            .unwrap();

    let col_names: Vec<String> = pragma_shows.into_iter().map(|col| col.1).collect();
    assert!(
        col_names.contains(&"metadata_cached".to_string()),
        "shows table missing metadata_cached"
    );
    assert!(
        col_names.contains(&"imdb_id".to_string()),
        "shows table missing imdb_id"
    );
    assert!(
        col_names.contains(&"tvdb_id".to_string()),
        "shows table missing tvdb_id"
    );

    // Check idx_shows_metadata_cached index
    let indexes: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_shows_metadata_cached'"
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(indexes.len(), 1, "idx_shows_metadata_cached index missing");

    // Check schedule_items columns: network_name, show_id
    let pragma_sched: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(schedule_items)")
            .fetch_all(&pool)
            .await
            .unwrap();
    let sched_cols: Vec<String> = pragma_sched.into_iter().map(|col| col.1).collect();
    assert!(
        sched_cols.contains(&"network_name".to_string()),
        "schedule_items missing network_name"
    );
    assert!(
        sched_cols.contains(&"show_id".to_string()),
        "schedule_items missing show_id"
    );
}

#[tokio::test]
async fn test_catalog_stats_sub_100ms_via_indexed_counts() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_stats_perf.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    // Insert 100 shows
    let mut shows = Vec::new();
    for i in 0..100 {
        shows.push(ShowSearchResult {
            id: format!("perf_show_{i}"),
            title: format!("Performance Show {i}"),
            release_year: Some(2020),
            overview: if i % 2 == 0 {
                Some("Overview".into())
            } else {
                None
            },
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(i as f64),
            imdb_id: None,
            tvdb_id: None,
        });
    }
    engine.upsert_shows(&shows).await.unwrap();

    let start = Instant::now();
    let stats = engine.get_catalog_stats().await.unwrap();
    let elapsed = start.elapsed();

    assert_eq!(stats.total_shows, 100);
    assert!(
        elapsed.as_millis() < 100,
        "get_catalog_stats took too long: {:?}",
        elapsed
    );
}

#[tokio::test]
async fn test_get_shows_missing_metadata_and_update_with_external_ids() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_missing_meta.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let shows = vec![ShowSearchResult {
        id: "show_unhydrated".into(),
        title: "Doctor Who".into(),
        release_year: Some(2005),
        overview: None,
        poster_url: None,
        provider_ids: vec!["bbc_iplayer".into()],
        popularity: Some(99.0),
        imdb_id: None,
        tvdb_id: None,
    }];
    engine.upsert_shows(&shows).await.unwrap();

    // Query shows missing metadata (checks metadata_cached = 0)
    let missing = engine.get_shows_missing_metadata(10).await.unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].id, "show_unhydrated");

    // Update show metadata with external IDs: imdb_id and tvdb_id
    engine
        .update_show_metadata(
            "show_unhydrated",
            Some("https://image.tmdb.org/t/p/w500/dw.jpg"),
            Some(2005),
            Some("The Doctor travels through time and space."),
            Some("tt0436992"),
            Some("78804"),
        )
        .await
        .unwrap();

    // Now missing metadata should return 0 shows because metadata_cached = 1
    let missing_after = engine.get_shows_missing_metadata(10).await.unwrap();
    assert_eq!(missing_after.len(), 0);

    // Verify get_show_id_by_imdb returns show_unhydrated
    let resolved_id = engine.get_show_id_by_imdb("tt0436992").await.unwrap();
    assert_eq!(resolved_id, Some("show_unhydrated".to_string()));

    // Verify unknown imdb_id returns None
    let unknown = engine.get_show_id_by_imdb("tt0000000").await.unwrap();
    assert_eq!(unknown, None);
}
