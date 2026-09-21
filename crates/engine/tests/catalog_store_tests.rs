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
        },
        ShowSearchResult {
            id: "show_2".into(),
            title: "House of the Dragon".into(),
            release_year: Some(2022),
            overview: Some("Prequel series tracking House Targaryen.".into()),
            poster_url: Some("https://example.com/hotd.jpg".into()),
            provider_ids: vec!["sky_tv".into(), "now_tv".into()],
        },
        ShowSearchResult {
            id: "show_3".into(),
            title: "Slow Horses".into(),
            release_year: Some(2022),
            overview: Some("Dysfunctional MI5 administrative purgatory Slough House.".into()),
            poster_url: None,
            provider_ids: vec!["apple_tv_plus".into()],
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
        },
        ShowSearchResult {
            id: "show_unhydrated_2".into(),
            title: "Unhydrated Show 2".into(),
            release_year: Some(2020),
            overview: Some("Some overview".into()),
            poster_url: Some("https://image.tmdb.org/t/p/w500/remote.jpg".into()),
            provider_ids: vec![],
        },
        ShowSearchResult {
            id: "show_hydrated_3".into(),
            title: "Hydrated Show 3".into(),
            release_year: Some(2021),
            overview: Some("Hydrated overview".into()),
            poster_url: Some("/api/v1/images/posters/hydrated.jpg".into()),
            provider_ids: vec![],
        },
    ];

    engine.upsert_shows(&shows).await.unwrap();

    // Query unhydrated shows: show 1 and show 2 should be returned, show 3 already has local poster
    let unhydrated = engine.get_unhydrated_popular_shows(10).await.unwrap();
    assert_eq!(unhydrated.len(), 2);
    assert!(unhydrated.contains(&"show_unhydrated_1".to_string()));
    assert!(unhydrated.contains(&"show_unhydrated_2".to_string()));
    assert!(!unhydrated.contains(&"show_hydrated_3".to_string()));

    // Now update show 1 metadata
    engine
        .update_show_metadata(
            "show_unhydrated_1",
            Some("/api/v1/images/posters/show_1.jpg"),
            Some(2023),
            Some("New enriched overview"),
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
        Some("/api/v1/images/posters/show_1.jpg")
    );

    // After hydration, querying unhydrated should only return show 2
    let remaining = engine.get_unhydrated_popular_shows(10).await.unwrap();
    assert_eq!(remaining, vec!["show_unhydrated_2".to_string()]);
}
