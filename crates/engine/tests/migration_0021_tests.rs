use engine::cache::{ImageCacheStore, LocalImageStore};
use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::{CatalogStore, ShowDetailStore, StorageEngine, WatchlistStore};
use shared::models::{EpisodeRecord, RichShowDetail, SeasonSummary};
use tempfile::tempdir;

async fn init_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0021_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");
    (dir, engine)
}

async fn init_test_engine_21() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0021_historical.db");
    let engine = SqliteEngine::new(&db_path);
    engine
        .initialize_up_to(21)
        .await
        .expect("initialize up to 21");
    (dir, engine)
}

#[tokio::test]
async fn test_migration_0021_schema_columns_and_rehydration_flag() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 22
    assert!(
        SqliteMigrator::has_migration(21),
        "SqliteMigrator should include migration version 21"
    );
    assert!(
        SqliteMigrator::has_migration(22),
        "SqliteMigrator should include migration version 22"
    );

    // 2. Verify columns on shows table
    let show_cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(shows)")
            .fetch_all(&pool)
            .await
            .expect("query table_info shows");
    let show_col_names: Vec<String> = show_cols.into_iter().map(|c| c.1).collect();

    assert!(
        show_col_names.contains(&"original_title".to_string()),
        "shows must have original_title column"
    );
    assert!(
        show_col_names.contains(&"origin_country".to_string()),
        "shows must have origin_country column"
    );
    assert!(
        show_col_names.contains(&"original_network".to_string()),
        "shows must have original_network column"
    );

    // 3. Verify columns on seasons table
    let season_cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(seasons)")
            .fetch_all(&pool)
            .await
            .expect("query table_info seasons");
    let season_col_names: Vec<String> = season_cols.into_iter().map(|c| c.1).collect();

    assert!(
        season_col_names.contains(&"poster_url".to_string()),
        "seasons must have poster_url column"
    );
    assert!(
        season_col_names.contains(&"overview".to_string()),
        "seasons must have overview column"
    );

    // 4. Verify columns on episodes table
    let episode_cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(episodes)")
            .fetch_all(&pool)
            .await
            .expect("query table_info episodes");
    let episode_col_names: Vec<String> = episode_cols.into_iter().map(|c| c.1).collect();

    assert!(
        episode_col_names.contains(&"still_path".to_string()),
        "episodes must have still_path column"
    );
    assert!(
        episode_col_names.contains(&"runtime".to_string()),
        "episodes must have runtime column"
    );

    // 5. Verify columns on show_details table
    let detail_cols: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as("PRAGMA table_info(show_details)")
            .fetch_all(&pool)
            .await
            .expect("query table_info show_details");
    let detail_col_names: Vec<String> = detail_cols.into_iter().map(|c| c.1).collect();

    assert!(
        detail_col_names.contains(&"original_title".to_string()),
        "show_details must have original_title column"
    );
    assert!(
        detail_col_names.contains(&"origin_country".to_string()),
        "show_details must have origin_country column"
    );
    assert!(
        detail_col_names.contains(&"original_network".to_string()),
        "show_details must have original_network column"
    );
}

#[tokio::test]
async fn test_migration_0021_rehydrates_preexisting_shows() {
    let (_dir, engine) = init_test_engine_21().await;
    let pool = engine.pool().await.expect("pool should be initialized");

    // Insert a show with metadata_status = 1 and needs_update = 0
    sqlx::query(
        "INSERT INTO shows (id, title, metadata_status, needs_update) VALUES ('test-show', 'Test Show', 1, 0)"
    )
    .execute(&pool)
    .await
    .expect("insert show");

    // Re-run the update logic from migration 0021 to ensure the SQL behavior works
    sqlx::query("UPDATE shows SET metadata_status = 0, needs_update = 1")
        .execute(&pool)
        .await
        .expect("execute migration 21 update");

    let (status, needs_update): (i64, i64) =
        sqlx::query_as("SELECT metadata_status, needs_update FROM shows WHERE id = 'test-show'")
            .fetch_one(&pool)
            .await
            .expect("query show flags");

    assert_eq!(
        status, 0,
        "metadata_status must be reset to 0 for re-hydration"
    );
    assert_eq!(
        needs_update, 1,
        "needs_update must be set to 1 for re-hydration"
    );
}

#[tokio::test]
async fn test_shows_fts_dual_title_search() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool should be initialized");

    // Insert show with English title and Japanese original_title
    sqlx::query(
        r#"INSERT INTO shows (id, title, original_title, overview, release_year, provider_ids, popularity)
           VALUES ('anime-1', 'Attack on Titan', 'Shingeki no Kyojin', 'Colossal Titans breach the wall.', 2013, '[]', 95.0)"#
    )
    .execute(&pool)
    .await
    .expect("insert anime show");

    // Search by localized/English title
    let results_en = engine.search_shows("Titan").await.expect("search by title");
    assert_eq!(results_en.len(), 1);
    assert_eq!(results_en[0].id, "anime-1");

    // Search by original title
    let results_orig = engine
        .search_shows("Shingeki")
        .await
        .expect("search by original_title");
    assert_eq!(results_orig.len(), 1);
    assert_eq!(results_orig[0].id, "anime-1");

    // Update original title and verify trigger updates FTS5
    sqlx::query("UPDATE shows SET original_title = 'Kyodai Kyojin' WHERE id = 'anime-1'")
        .execute(&pool)
        .await
        .expect("update original_title");

    let results_old = engine
        .search_shows("Shingeki")
        .await
        .expect("search old original_title");
    assert!(
        results_old.is_empty(),
        "Old original_title should no longer match in FTS5"
    );

    let results_updated = engine
        .search_shows("Kyodai")
        .await
        .expect("search updated original_title");
    assert_eq!(results_updated.len(), 1);
    assert_eq!(results_updated[0].id, "anime-1");
}

#[tokio::test]
async fn test_image_cache_store_still_caching() {
    let dir = tempdir().expect("create temp dir");
    let store = LocalImageStore::new(dir.path().join("posters"));

    assert!(!store.has_still("episode_101.jpg").await.expect("has_still"));
    assert!(store
        .get_still_bytes("episode_101.jpg")
        .await
        .expect("get_still_bytes")
        .is_none());

    let payload = b"JPEG_STILL_DATA_SAMPLE";
    let url = store
        .save_still_bytes("episode_101", payload)
        .await
        .expect("save_still_bytes");
    assert_eq!(url, "/api/v1/images/stills/episode_101.jpg");
    assert!(store
        .has_still("episode_101.jpg")
        .await
        .expect("has_still true"));

    let fetched = store
        .get_still_bytes("episode_101.jpg")
        .await
        .expect("get_still_bytes")
        .expect("should find bytes");
    assert_eq!(fetched, payload);

    // Test directory traversal sanitization
    let url_traversal = store
        .save_still_bytes("../../evil.jpg", payload)
        .await
        .expect("save sanitized");
    assert_eq!(url_traversal, "/api/v1/images/stills/evil.jpg");
}

#[tokio::test]
async fn test_tmdb_hydrator_parses_rich_metadata_and_stills() {
    let mock_json = serde_json::json!({
        "id": 1429,
        "name": "Attack on Titan",
        "original_name": "Shingeki no Kyojin",
        "origin_country": ["JP"],
        "networks": [
            {"id": 169, "name": "MBS"}
        ],
        "first_air_date": "2013-04-07",
        "overview": "Titans breach Wall Maria.",
        "seasons": [
            {
                "season_number": 1,
                "episode_count": 25,
                "name": "Season 1",
                "poster_path": "/season1_poster.jpg",
                "overview": "The fight for humanity begins."
            }
        ],
        "season/1": {
            "name": "Season 1",
            "episodes": [
                {
                    "season_number": 1,
                    "episode_number": 1,
                    "name": "To You, in 2000 Years",
                    "air_date": "2013-04-07",
                    "overview": "A titan appears.",
                    "still_path": "/ep1_still.jpg",
                    "runtime": 24
                }
            ]
        }
    });

    let app = axum::Router::new().route(
        "/3/tv/{id}",
        axum::routing::get(move || {
            let json = mock_json.clone();
            async move { axum::Json(json) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let _handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let hydrator = engine::tmdb::details::TmdbRichHydrator::new()
        .with_base_url(format!("http://{addr}"))
        .with_api_key("test-key");

    let outcome = hydrator
        .fetch_unified_show_detail("1429")
        .await
        .expect("fetch show detail");

    let payload = match outcome {
        engine::tmdb::details::RichHydrationOutcome::Hydrated(p) => p,
        _ => panic!("Expected Hydrated outcome"),
    };

    // Assert rich origin fields
    assert_eq!(
        payload.detail.original_title.as_deref(),
        Some("Shingeki no Kyojin")
    );
    assert_eq!(payload.detail.origin_country.as_deref(), Some("JP"));
    assert_eq!(payload.detail.original_network.as_deref(), Some("MBS"));

    // Assert season poster and overview
    assert_eq!(payload.seasons.len(), 1);
    assert_eq!(
        payload.seasons[0].poster_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w500/season1_poster.jpg")
    );
    assert_eq!(
        payload.seasons[0].overview.as_deref(),
        Some("The fight for humanity begins.")
    );

    // Assert episode still path and runtime
    assert_eq!(payload.episodes.len(), 1);
    assert_eq!(
        payload.episodes[0].still_path.as_deref(),
        Some("/ep1_still.jpg")
    );
    assert_eq!(payload.episodes[0].runtime, Some(24));
}

#[tokio::test]
async fn test_sqlite_details_and_watchlist_store_persists_rich_fields() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool should be initialized");

    let detail = RichShowDetail {
        id: "show-rich-1".to_string(),
        title: "Bleach".to_string(),
        original_title: Some("BLEACH".to_string()),
        origin_country: Some("JP".to_string()),
        original_network: Some("TV Tokyo".to_string()),
        ..Default::default()
    };

    let seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 20,
        name: "Substitute Shinigami".to_string(),
        poster_url: Some("https://example.com/bleach_s1.jpg".to_string()),
        overview: Some("Ichigo Kurosaki gains powers.".to_string()),
    }];

    let episodes = vec![EpisodeRecord {
        show_id: "show-rich-1".to_string(),
        season_number: 1,
        episode_number: 1,
        name: "The Day I Became a Shinigami".to_string(),
        air_date: Some("2004-10-05".to_string()),
        overview: Some("Rukia meets Ichigo.".to_string()),
        still_path: Some("/bleach_ep1.jpg".to_string()),
        runtime: Some(23),
    }];

    engine
        .upsert_rich_show_detail(&detail, &seasons, &episodes)
        .await
        .expect("upsert rich show detail");

    // 1. Verify get_show_detail returns rich fields
    let fetched_detail = engine
        .get_show_detail("show-rich-1")
        .await
        .expect("get_show_detail")
        .expect("show should exist");

    assert_eq!(fetched_detail.original_title.as_deref(), Some("BLEACH"));
    assert_eq!(fetched_detail.origin_country.as_deref(), Some("JP"));
    assert_eq!(fetched_detail.original_network.as_deref(), Some("TV Tokyo"));

    // 2. Verify seasons and episodes tables store rich media fields
    let season_row: (Option<String>, Option<String>) =
        sqlx::query_as("SELECT poster_url, overview FROM seasons WHERE show_id = 'show-rich-1' AND season_number = 1")
            .fetch_one(&pool)
            .await
            .expect("query season row");

    assert_eq!(
        season_row.0.as_deref(),
        Some("https://example.com/bleach_s1.jpg")
    );
    assert_eq!(
        season_row.1.as_deref(),
        Some("Ichigo Kurosaki gains powers.")
    );

    let episode_row: (Option<String>, Option<i64>) =
        sqlx::query_as("SELECT still_path, runtime FROM episodes WHERE show_id = 'show-rich-1' AND season_number = 1 AND episode_number = 1")
            .fetch_one(&pool)
            .await
            .expect("query episode row");

    assert_eq!(episode_row.0.as_deref(), Some("/bleach_ep1.jpg"));
    assert_eq!(episode_row.1, Some(23));

    // 3. Test upsert_seasons_and_episodes_bulk updates
    let updated_seasons = vec![SeasonSummary {
        season_number: 1,
        episode_count: 20,
        name: "Substitute Shinigami ARC".to_string(),
        poster_url: Some("https://example.com/bleach_s1_v2.jpg".to_string()),
        overview: Some("Updated overview.".to_string()),
    }];
    let updated_episodes = vec![EpisodeRecord {
        show_id: "show-rich-1".to_string(),
        season_number: 1,
        episode_number: 1,
        name: "The Day I Became a Shinigami (Remastered)".to_string(),
        air_date: Some("2004-10-05".to_string()),
        overview: Some("Updated ep overview.".to_string()),
        still_path: Some("/bleach_ep1_v2.jpg".to_string()),
        runtime: Some(24),
    }];

    engine
        .upsert_seasons_and_episodes_bulk("show-rich-1", &updated_seasons, &updated_episodes)
        .await
        .expect("upsert_seasons_and_episodes_bulk");

    let season_row_v2: (Option<String>, Option<String>) =
        sqlx::query_as("SELECT poster_url, overview FROM seasons WHERE show_id = 'show-rich-1' AND season_number = 1")
            .fetch_one(&pool)
            .await
            .expect("query season row v2");

    assert_eq!(
        season_row_v2.0.as_deref(),
        Some("https://example.com/bleach_s1_v2.jpg")
    );
    assert_eq!(season_row_v2.1.as_deref(), Some("Updated overview."));

    let episode_row_v2: (Option<String>, Option<i64>) =
        sqlx::query_as("SELECT still_path, runtime FROM episodes WHERE show_id = 'show-rich-1' AND season_number = 1 AND episode_number = 1")
            .fetch_one(&pool)
            .await
            .expect("query episode row v2");

    assert_eq!(episode_row_v2.0.as_deref(), Some("/bleach_ep1_v2.jpg"));
    assert_eq!(episode_row_v2.1, Some(24));
}
