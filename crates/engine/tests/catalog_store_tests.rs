use engine::sqlite::SqliteEngine;
use engine::traits::{CatalogStore, StorageEngine};
use shared::models::{CatalogSyncMetadata, ShowSearchResult, SyncOutcome};

#[tokio::test]
async fn test_sqlite_catalog_store_search_exact_and_prefix() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_search.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let shows = vec![
        ShowSearchResult {
            id: "show_1".into(),
            title: "Doctor Who".into(),
            release_year: Some(2005),
            overview: Some("The Doctor travels through time and space.".into()),
            poster_url: Some("https://example.com/docwho.jpg".into()),
            provider_ids: vec!["bbc_iplayer".into()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_2".into(),
            title: "House of the Dragon".into(),
            release_year: Some(2022),
            overview: Some("Prequel series tracking House Targaryen.".into()),
            poster_url: Some("https://example.com/hotd.jpg".into()),
            provider_ids: vec!["sky_tv".into(), "now_tv".into()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_3".into(),
            title: "Slow Horses".into(),
            release_year: Some(2022),
            overview: Some("Dysfunctional MI5 administrative purgatory Slough House.".into()),
            poster_url: None,
            provider_ids: vec!["apple_tv_plus".into()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_v".into(),
            title: "V".into(),
            release_year: Some(1983),
            overview: Some("Visitors from another world arrive on Earth.".into()),
            poster_url: None,
            provider_ids: vec!["itvx".into()],
            popularity: Some(15.0),
            imdb_id: None,
            tvdb_id: None,
        },
    ];

    engine
        .upsert_shows(&shows)
        .await
        .expect("Failed to upsert shows");

    // Exact title word search
    let results = engine.search_shows("Doctor").await.expect("Search failed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "show_1");
    assert_eq!(results[0].title, "Doctor Who");
    assert_eq!(results[0].release_year, Some(2005));
    assert_eq!(results[0].provider_ids, vec!["bbc_iplayer".to_string()]);

    // Single-character show title search (e.g. "V", "X")
    let results = engine
        .search_shows("V")
        .await
        .expect("Single-character search failed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "show_v");
    assert_eq!(results[0].title, "V");

    // Prefix search
    let results = engine.search_shows("slo").await.expect("Search failed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].title, "Slow Horses");

    // Overview search
    let results = engine
        .search_shows("Targaryen")
        .await
        .expect("Search failed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].title, "House of the Dragon");
}

#[tokio::test]
async fn test_sqlite_catalog_store_search_with_special_characters_and_colons() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_special_chars.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let shows = vec![
        ShowSearchResult {
            id: "show_star_trek".into(),
            title: "Star Trek: Strange New Worlds".into(),
            release_year: Some(2022),
            overview: Some("Captain Pike commands the USS Enterprise.".into()),
            poster_url: None,
            provider_ids: vec!["paramount_plus".into()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_line_duty".into(),
            title: "Line of Duty".into(),
            release_year: Some(2012),
            overview: Some(
                "AC-12: Anti-corruption police unit investigating 'bent coppers'.".into(),
            ),
            poster_url: None,
            provider_ids: vec!["bbc_iplayer".into()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
    ];

    engine
        .upsert_shows(&shows)
        .await
        .expect("Failed to upsert shows");

    // Query containing colon and quotes
    let results = engine
        .search_shows("Star Trek: \"Strange\"")
        .await
        .expect("Search with colon and quotes failed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "show_star_trek");

    // Query containing hyphens and parens
    let results = engine
        .search_shows("(Anti-corruption)")
        .await
        .expect("Search with hyphens and parens failed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "show_line_duty");

    // Empty/whitespace/only special chars returns empty list safely without SQL syntax error
    let results = engine
        .search_shows(":::***'''---")
        .await
        .expect("Search with only special characters failed");
    assert!(results.is_empty());
}

#[tokio::test]
async fn test_sqlite_catalog_store_stats_and_sync_metadata() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_catalog_meta.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    // Initial state: empty
    let stats = engine
        .get_catalog_stats()
        .await
        .expect("Failed to get initial stats");
    assert_eq!(stats.total_shows, 0);
    assert!(stats.last_synced_at.is_none());

    let meta = engine
        .get_sync_metadata()
        .await
        .expect("Failed to get initial metadata");
    assert!(meta.is_none());

    // Insert show and set metadata
    let shows = vec![ShowSearchResult {
        id: "show_1".into(),
        title: "Sherlock".into(),
        release_year: Some(2010),
        overview: Some("Baker Street detective".into()),
        poster_url: None,
        provider_ids: vec!["bbc_iplayer".into()],
        popularity: None,
        imdb_id: None,
        tvdb_id: None,
    }];
    engine.upsert_shows(&shows).await.expect("Upsert failed");

    let sync_meta = CatalogSyncMetadata {
        last_synced_at: "2026-09-16T12:30:00Z".into(),
        outcome: SyncOutcome::Success,
        total_synced: 1,
    };
    engine
        .set_sync_metadata(&sync_meta)
        .await
        .expect("Set sync metadata failed");

    // Verify stats updated
    let updated_stats = engine
        .get_catalog_stats()
        .await
        .expect("Failed to get stats");
    assert_eq!(updated_stats.total_shows, 1);
    assert_eq!(
        updated_stats.last_synced_at,
        Some("2026-09-16T12:30:00Z".to_string())
    );

    // Verify metadata retrieved
    let retrieved = engine
        .get_sync_metadata()
        .await
        .expect("Failed to get sync metadata")
        .expect("Expected metadata to exist");
    assert_eq!(retrieved.last_synced_at, "2026-09-16T12:30:00Z");
    assert_eq!(retrieved.outcome, SyncOutcome::Success);
    assert_eq!(retrieved.total_synced, 1);

    // Update metadata with partial failure
    let update_meta2 = CatalogSyncMetadata {
        last_synced_at: "2026-09-16T12:35:00Z".into(),
        outcome: SyncOutcome::PartialFailure("1 network timeout".into()),
        total_synced: 1,
    };
    engine
        .set_sync_metadata(&update_meta2)
        .await
        .expect("Set sync metadata update failed");

    let retrieved2 = engine
        .get_sync_metadata()
        .await
        .expect("Failed to get updated metadata")
        .expect("Expected metadata to exist");
    assert_eq!(retrieved2.last_synced_at, "2026-09-16T12:35:00Z");
    assert_eq!(
        retrieved2.outcome,
        SyncOutcome::PartialFailure("1 network timeout".into())
    );
}

#[tokio::test]
async fn test_sqlite_catalog_store_uninitialized_returns_error() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("uninit.db");
    let engine = SqliteEngine::new(&db_path);

    assert!(engine.search_shows("test").await.is_err());
    assert!(engine.upsert_shows(&[]).await.is_err());
    assert!(engine.get_catalog_stats().await.is_err());
    assert!(engine.get_sync_metadata().await.is_err());
    assert!(engine
        .set_sync_metadata(&CatalogSyncMetadata {
            last_synced_at: "now".into(),
            outcome: SyncOutcome::Success,
            total_synced: 0,
        })
        .await
        .is_err());
}

#[tokio::test]
async fn test_sqlite_catalog_store_sync_metadata_fallback() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("fallback.db");
    let engine = SqliteEngine::new(&db_path);

    engine.initialize().await.unwrap();
    let pool = engine.pool().await.unwrap();

    // Directly insert a non-JSON string outcome into catalog_sync_metadata
    sqlx::query(
        "INSERT INTO catalog_sync_metadata (id, last_synced_at, outcome, total_synced) VALUES (1, '2026-09-16T12:00:00Z', 'raw_unstructured_failure_message', 5)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let meta = engine.get_sync_metadata().await.unwrap().unwrap();
    assert_eq!(meta.last_synced_at, "2026-09-16T12:00:00Z");
    assert_eq!(meta.total_synced, 5);
    assert_eq!(
        meta.outcome,
        SyncOutcome::Failed("raw_unstructured_failure_message".to_string())
    );
}

#[tokio::test]
async fn test_sqlite_catalog_store_unhydrated_shows_and_metadata_update() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("unhydrated.db");
    let engine = SqliteEngine::new(&db_path);

    engine.initialize().await.unwrap();

    let shows = vec![
        ShowSearchResult {
            id: "show_unhydrated_1".into(),
            title: "Unhydrated Show 1".into(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_unhydrated_2".into(),
            title: "Unhydrated Show 2".into(),
            release_year: Some(2020),
            overview: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/remote.jpg".into()),
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_hydrated_3".into(),
            title: "Hydrated Show 3".into(),
            release_year: Some(2021),
            overview: Some("Hydrated overview".into()),
            poster_url: Some("https://image.tmdb.org/t/p/w500/hydrated.jpg".into()),
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
    ];

    engine.upsert_shows(&shows).await.unwrap();
    let pool = engine.pool().await.unwrap();
    sqlx::query("INSERT INTO show_details (show_id) VALUES ('show_hydrated_3')")
        .execute(&pool)
        .await
        .unwrap();

    // Query unhydrated shows: show 1 and show 2 should be returned, show 3 already has overview
    let unhydrated: Vec<String> = engine
        .get_shows_needing_hydration(10)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(unhydrated.len(), 2);
    assert!(unhydrated.contains(&"show_unhydrated_1".to_string()));
    assert!(unhydrated.contains(&"show_unhydrated_2".to_string()));
    assert!(!unhydrated.contains(&"show_hydrated_3".to_string()));

    // Now update show 1 metadata
    engine
        .update_show_metadata(
            "show_unhydrated_1",
            Some("https://image.tmdb.org/t/p/w500/show_1.jpg"),
            Some(2023),
            Some("New enriched overview"),
            None,
            None,
        )
        .await
        .unwrap();

    let updated = engine
        .get_show_by_id("show_unhydrated_1")
        .await
        .unwrap()
        .expect("Show should exist");
    assert_eq!(updated.release_year, Some(2023));
    assert_eq!(updated.overview.as_deref(), Some("New enriched overview"));
    assert_eq!(
        updated.poster_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w500/show_1.jpg")
    );

    // After hydration, querying unhydrated should only return show 2
    let remaining: Vec<String> = engine
        .get_shows_needing_hydration(10)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(remaining, vec!["show_unhydrated_2".to_string()]);
}

#[tokio::test]
async fn test_sqlite_popularity_migration_and_busy_timeout() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_popularity_busy.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // Verify popularity column exists on shows
    let row: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM pragma_table_info('shows') WHERE name = 'popularity'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row.0, 1, "popularity column should exist on shows table");

    // Verify descending index exists on shows
    let index_row: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = 'shows' AND name = 'idx_shows_popularity_desc'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        index_row.0, 1,
        "descending index on shows(popularity DESC) should exist"
    );

    // Verify busy timeout:
    let busy_timeout_row: (i64,) = sqlx::query_as("PRAGMA busy_timeout")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        busy_timeout_row.0, 30000,
        "busy_timeout should be 30000 ms (30s)"
    );
}

#[tokio::test]
async fn test_sqlite_busy_timeout_lock_resilience() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_lock_resilience.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // Spawn a task that acquires an exclusive write lock and holds it for 400ms
    let pool_clone = pool.clone();
    let lock_task = tokio::spawn(async move {
        let mut tx = pool_clone.begin().await.unwrap();
        sqlx::query("INSERT INTO shows (id, title) VALUES ('lock_1', 'Lock Show')")
            .execute(&mut *tx)
            .await
            .unwrap();
        tokio::time::sleep(tokio::time::Duration::from_millis(400)).await;
        tx.commit().await.unwrap();
    });

    // Short sleep so the lock_task starts first
    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

    // Concurrently attempt to write via engine.upsert_shows; with 30s busy timeout, it waits for the lock and succeeds
    let start = tokio::time::Instant::now();
    let shows = vec![ShowSearchResult {
        id: "lock_2".into(),
        title: "Lock Show 2".into(),
        release_year: Some(2026),
        overview: None,
        poster_url: None,
        provider_ids: vec![],
        popularity: None,
        imdb_id: None,
        tvdb_id: None,
    }];
    engine.upsert_shows(&shows).await.unwrap();
    let elapsed = start.elapsed();

    lock_task.await.unwrap();
    let show2 = engine.get_show_by_id("lock_2").await.unwrap();
    assert!(show2.is_some());
    assert_eq!(show2.unwrap().title, "Lock Show 2");
    assert!(elapsed >= tokio::time::Duration::from_millis(200));
}

#[tokio::test]
async fn test_sqlite_catalog_store_get_existing_show_titles() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_get_existing_titles.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let initial = engine.get_existing_show_titles().await.unwrap();
    assert!(initial.is_empty());

    let shows = vec![
        ShowSearchResult {
            id: "s1".into(),
            title: "Title One".into(),
            release_year: Some(2020),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(10.0),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "s2".into(),
            title: "Title Two".into(),
            release_year: Some(2021),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(20.0),
            imdb_id: None,
            tvdb_id: None,
        },
    ];
    engine.upsert_shows(&shows).await.unwrap();

    let mapping = engine.get_existing_show_titles().await.unwrap();
    assert_eq!(mapping.len(), 2);
    assert_eq!(mapping.get("s1").unwrap(), "Title One");
    assert_eq!(mapping.get("s2").unwrap(), "Title Two");
}

#[tokio::test]
async fn test_sqlite_catalog_store_unhydrated_shows_popularity_descending() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_unhydrated_popularity.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let shows = vec![
        ShowSearchResult {
            id: "low_pop".into(),
            title: "Low Popularity Show".into(),
            release_year: Some(2020),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(5.2),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "high_pop".into(),
            title: "High Popularity Show".into(),
            release_year: Some(2021),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(99.8),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "mid_pop".into(),
            title: "Mid Popularity Show".into(),
            release_year: Some(2022),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(42.0),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "hydrated_pop".into(),
            title: "Hydrated Show".into(),
            release_year: Some(2023),
            overview: Some("Hydrated overview".into()),
            poster_url: Some("https://image.tmdb.org/t/p/w500/hydrated.jpg".into()),
            provider_ids: vec![],
            popularity: Some(150.0),
            imdb_id: None,
            tvdb_id: None,
        },
    ];
    engine.upsert_shows(&shows).await.unwrap();
    let pool = engine.pool().await.unwrap();
    sqlx::query("INSERT INTO show_details (show_id) VALUES ('hydrated_pop')")
        .execute(&pool)
        .await
        .unwrap();

    let unhydrated: Vec<String> = engine
        .get_shows_needing_hydration(10)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(unhydrated, vec!["high_pop", "mid_pop", "low_pop"]);
}

#[tokio::test]
async fn test_sqlite_fts_trigger_only_fires_on_title_or_overview_change() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_fts_trigger.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");
    let pool = engine.pool().await.expect("Pool must be available");

    // 1. Verify trigger definition strictly specifies OF title, overview
    let (trigger_sql,): (String,) = sqlx::query_as(
        "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'shows_au'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        trigger_sql.contains("AFTER UPDATE OF title, overview ON shows")
            || trigger_sql.contains("AFTER UPDATE OF title, original_title, overview ON shows"),
        "shows_au trigger must only target title and overview updates"
    );

    let shows = vec![ShowSearchResult {
        id: "show_trigger".into(),
        title: "Severance".into(),
        release_year: Some(2022),
        overview: Some(
            "Mark leads a team of office workers whose memories have been surgically divided."
                .into(),
        ),
        poster_url: Some("https://image.tmdb.org/t/p/w500/severance.jpg".into()),
        provider_ids: vec!["apple_tv_plus".into()],
        popularity: Some(85.0),
        imdb_id: None,
        tvdb_id: None,
    }];
    engine.upsert_shows(&shows).await.unwrap();

    // Verify initial search works
    let results = engine.search_shows("surgically").await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "show_trigger");

    // Update ONLY poster_url (no overview change) via update_shows_metadata_batch
    engine
        .update_shows_metadata_batch(&[engine::traits::ShowMetadataUpdate {
            id: "show_trigger".into(),
            poster_url: Some("https://image.tmdb.org/t/p/w500/severance_v2.jpg".into()),
            release_year: None,
            overview: None,
            imdb_id: None,
            tvdb_id: None,
            ..Default::default()
        }])
        .await
        .unwrap();

    // Show must still be searchable by original overview
    let results_after_cache = engine.search_shows("surgically").await.unwrap();
    assert_eq!(results_after_cache.len(), 1);
    assert_eq!(results_after_cache[0].id, "show_trigger");

    // Now update overview via update_shows_metadata_batch
    engine
        .update_shows_metadata_batch(&[engine::traits::ShowMetadataUpdate {
            id: "show_trigger".into(),
            poster_url: None,
            release_year: None,
            overview: Some("A mysterious macrodata refinement procedure.".into()),
            imdb_id: None,
            tvdb_id: None,
            ..Default::default()
        }])
        .await
        .unwrap();

    // Verify search with new term works and old term no longer matches
    let results_new = engine.search_shows("macrodata").await.unwrap();
    assert_eq!(results_new.len(), 1);
    assert_eq!(results_new[0].id, "show_trigger");

    let results_old = engine.search_shows("surgically").await.unwrap();
    assert_eq!(results_old.len(), 0);
}

#[tokio::test]
async fn test_sqlite_fts_rowid_alignment_and_bulk_cte_update() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_fts_rowid.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");
    let pool = engine.pool().await.expect("Pool must be available");

    // 1. Verify triggers use rowid
    let (trigger_au,): (String,) = sqlx::query_as(
        "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'shows_au'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        trigger_au.contains("WHERE rowid = old.rowid"),
        "shows_au must use O(1) rowid lookup"
    );

    let (trigger_ai,): (String,) = sqlx::query_as(
        "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'shows_ai'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        trigger_ai.contains("new.rowid"),
        "shows_ai must insert matching new.rowid"
    );

    // 2. Insert test shows
    let shows = vec![
        ShowSearchResult {
            id: "show_r1".into(),
            title: "Andor".into(),
            release_year: Some(2022),
            overview: None,
            poster_url: None,
            provider_ids: vec!["disney_plus".into()],
            popularity: Some(99.0),
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_r2".into(),
            title: "The Bear".into(),
            release_year: Some(2022),
            overview: None,
            poster_url: None,
            provider_ids: vec!["disney_plus".into(), "hulu".into()],
            popularity: Some(95.0),
            imdb_id: None,
            tvdb_id: None,
        },
    ];
    engine.upsert_shows(&shows).await.unwrap();

    // Verify rowid alignment between shows and shows_fts
    let (aligned_count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM shows s JOIN shows_fts f ON s.rowid = f.rowid WHERE s.id = f.id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        aligned_count, 2,
        "Every show must align rowid with shows_fts"
    );

    // 3. Perform bulk CTE update
    let updates = vec![
        engine::traits::ShowMetadataUpdate {
            id: "show_r1".into(),
            poster_url: Some("https://image.tmdb.org/t/p/w500/andor.jpg".into()),
            release_year: Some(2022),
            overview: Some(
                "Cassian Andor embarks on a path destined to discover rebellion.".into(),
            ),
            imdb_id: None,
            tvdb_id: None,
            ..Default::default()
        },
        engine::traits::ShowMetadataUpdate {
            id: "show_r2".into(),
            poster_url: Some("https://image.tmdb.org/t/p/w500/thebear.jpg".into()),
            release_year: Some(2022),
            overview: Some(
                "A young chef from the fine dining world returns home to Chicago.".into(),
            ),
            imdb_id: None,
            tvdb_id: None,
            ..Default::default()
        },
    ];
    engine.update_shows_metadata_batch(&updates).await.unwrap();

    // 4. Verify fields updated correctly
    let r1 = engine.get_show_by_id("show_r1").await.unwrap().unwrap();
    assert_eq!(
        r1.poster_url,
        Some("https://image.tmdb.org/t/p/w500/andor.jpg".into())
    );
    assert_eq!(
        engine.get_raw_poster_url("show_r1").await.unwrap(),
        Some("https://image.tmdb.org/t/p/w500/andor.jpg".into())
    );
    assert_eq!(
        r1.overview,
        Some("Cassian Andor embarks on a path destined to discover rebellion.".into())
    );

    let r2 = engine.get_show_by_id("show_r2").await.unwrap().unwrap();
    assert_eq!(
        r2.poster_url,
        Some("https://image.tmdb.org/t/p/w500/thebear.jpg".into())
    );
    assert_eq!(
        r2.overview,
        Some("A young chef from the fine dining world returns home to Chicago.".into())
    );

    // 5. Verify search via FTS matches on updated overview
    let search_rebel = engine.search_shows("rebellion").await.unwrap();
    assert_eq!(search_rebel.len(), 1);
    assert_eq!(search_rebel[0].id, "show_r1");

    let search_chef = engine.search_shows("chef").await.unwrap();
    assert_eq!(search_chef.len(), 1);
    assert_eq!(search_chef[0].id, "show_r2");
}

#[tokio::test]
async fn test_get_catalog_stats_episodes_telemetry() {
    let temp_dir = tempfile::tempdir().expect("Failed to create temp dir");
    let db_path = temp_dir.path().join("test_catalog_episodes.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    // GIVEN a zero-show catalog database WHEN get_catalog_stats is requested THEN shows_with_episodes SHALL equal 0 without throwing an error
    let empty_stats = engine
        .get_catalog_stats()
        .await
        .expect("Failed to get empty stats");
    assert_eq!(empty_stats.total_shows, 0);
    assert_eq!(empty_stats.shows_with_episodes, 0);

    // GIVEN a SQLite database with 10 shows where 4 have episodes in seasons table
    let pool = engine.pool().await.expect("Failed to acquire pool");
    for i in 1..=10 {
        sqlx::query("INSERT INTO shows (id, title, popularity) VALUES ($1, $2, $3)")
            .bind(format!("show-{i}"))
            .bind(format!("Show {i}"))
            .bind(10.0 * i as f64)
            .execute(&pool)
            .await
            .expect("Failed to insert show");

        if i <= 4 {
            sqlx::query(
                "INSERT INTO seasons (show_id, season_number, name) VALUES ($1, 1, 'Season 1')",
            )
            .bind(format!("show-{i}"))
            .execute(&pool)
            .await
            .expect("Failed to insert season");
        }
    }

    // WHEN get_catalog_stats is executed
    let stats = engine
        .get_catalog_stats()
        .await
        .expect("Failed to get stats");

    // THEN shows_with_episodes SHALL equal 4
    assert_eq!(stats.total_shows, 10);
    assert_eq!(stats.shows_with_episodes, 4);
}
