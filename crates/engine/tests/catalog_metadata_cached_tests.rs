use axum::extract::Path as AxumPath;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use engine::cache::LocalImageStore;
use engine::sqlite::SqliteEngine;
use engine::tmdb::prefetch::query::{enrich_query_shows, QueryEnrichContext};
use engine::tmdb::prefetch::TmdbPrefetcher;
use engine::traits::{
    CatalogEnricher, CatalogStore, ScheduleProvider, StorageEngine, SubscriptionStore,
};
use engine::tvmaze::TvMazeClient;
use engine::MockSubscriptionStore;
use shared::models::ShowSearchResult;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

mod when_applying_migration_0011 {
    use super::*;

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

        // Check shows table columns: metadata_status, imdb_id, tvdb_id
        let pragma_shows: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as("PRAGMA table_info(shows)")
                .fetch_all(&pool)
                .await
                .unwrap();

        let col_names: Vec<String> = pragma_shows.into_iter().map(|col| col.1).collect();
        assert!(
            col_names.contains(&"metadata_status".to_string()),
            "shows table missing metadata_status"
        );
        assert!(
            col_names.contains(&"imdb_id".to_string()),
            "shows table missing imdb_id"
        );
        assert!(
            col_names.contains(&"tvdb_id".to_string()),
            "shows table missing tvdb_id"
        );

        // Check idx_shows_metadata_status index (renamed by migration 0012)
        let indexes: Vec<(String,)> = sqlx::query_as(
            "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_shows_metadata_status'"
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(indexes.len(), 1, "idx_shows_metadata_status index missing");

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
}

mod when_querying_catalog_stats {
    use super::*;

    #[tokio::test]
    async fn test_catalog_stats_sub_100ms_via_indexed_counts() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_stats_perf.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        let pool = engine.pool().await.unwrap();

        // GIVEN a catalog containing over 100,000 shows (BDD 1)
        // Populate 100,000 rows via Cartesian product CTE (10^5) for lightning-fast setup
        sqlx::query(
            r#"
            WITH
              d(x) AS (
                SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
                UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9
              ),
              num(n) AS (
                SELECT a.x + 10 * b.x + 100 * c.x + 1000 * d.x + 10000 * e.x + 1
                FROM d a, d b, d c, d d, d e
              )
            INSERT INTO shows (id, title, release_year, metadata_status, poster_status)
            SELECT 'perf_show_' || n, 'Performance Show ' || n, 2020, (n % 2), (n % 2)
            FROM num;
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        // WHEN get_catalog_stats is executed
        let start = Instant::now();
        let stats = engine.get_catalog_stats().await.unwrap();
        let elapsed = start.elapsed();

        // THEN the response is returned in under 100 milliseconds
        assert_eq!(stats.total_shows, 100000);
        assert_eq!(stats.detailed_shows, 50000);
        assert_eq!(stats.cached_images, 50000);
        assert!(
            elapsed.as_millis() < 100,
            "get_catalog_stats took too long on 100k shows: {:?}",
            elapsed
        );
    }
}

mod when_querying_shows_missing_metadata {
    use super::*;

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

        // Query shows missing metadata (checks metadata_status = 0)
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

        // Now missing metadata should return 0 shows because metadata_status = 1
        let missing_after = engine.get_shows_missing_metadata(10).await.unwrap();
        assert_eq!(missing_after.len(), 0);

        // Verify get_show_id_by_imdb returns show_unhydrated
        let resolved_id = engine.get_show_id_by_imdb("tt0436992").await.unwrap();
        assert_eq!(resolved_id, Some("show_unhydrated".to_string()));

        // Verify unknown imdb_id returns None
        let unknown = engine.get_show_id_by_imdb("tt0000000").await.unwrap();
        assert_eq!(unknown, None);
    }
}

mod when_enriching_search_queries_just_in_time {
    use super::*;

    #[tokio::test]
    async fn test_jit_search_enrichment_backfills_imdb_id_bdd() {
        // BDD 2: GIVEN a user searches for an unhydrated show WHEN the JIT enrich_query_shows handler executes
        // THEN it calls the DRY helper method to append external_ids and instantly backfills the IMDb ID.
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("jit_enrich_bdd.db");
        let engine = Arc::new(SqliteEngine::new(&db_path));
        engine.initialize().await.unwrap();

        let cache_dir = temp_dir.path().join("posters_jit");
        let image_store = Arc::new(LocalImageStore::new(&cache_dir));

        let app = Router::new()
            .route(
                "/3/tv/{id}",
                get(|AxumPath(id): AxumPath<String>| async move {
                    Json(serde_json::json!({
                        "id": id,
                        "overview": "The Doctor is an alien Time Lord.",
                        "first_air_date": "2005-03-26",
                        "poster_path": "/dw_jit.jpg",
                        "external_ids": {
                            "imdb_id": "tt0436992",
                            "tvdb_id": 78804
                        }
                    }))
                }),
            )
            .route(
                "/t/p/w500/{filename}",
                get(|| async {
                    (
                        [(axum::http::header::CONTENT_TYPE, "image/jpeg")],
                        vec![0xFF, 0xD8, 0xFF, 0xE0, 0x11, 0x22],
                    )
                        .into_response()
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        engine
            .upsert_shows(&[ShowSearchResult {
                id: "show_jit_dw".into(),
                title: "Doctor Who".into(),
                release_year: None,
                overview: None,
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: Some(88.0),
                imdb_id: None,
                tvdb_id: None,
            }])
            .await
            .unwrap();

        let req_client = reqwest::Client::new();
        let in_flight = Arc::new(Mutex::new(HashSet::new()));
        let ctx = QueryEnrichContext {
            client: &req_client,
            base_url: &format!("http://{addr}/3"),
            image_base_url: &format!("http://{addr}/t/p/w500"),
            api_key: None,
            in_flight: &in_flight,
        };

        let search_results = enrich_query_shows(ctx, "Doctor", engine.clone(), image_store.clone())
            .await
            .unwrap();

        assert_eq!(search_results.len(), 1);
        assert_eq!(search_results[0].id, "show_jit_dw");

        // Wait for background enrichment task to backfill IMDb ID into SQLite
        let mut backfilled = false;
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            if let Some(show) = engine.get_show_by_id("show_jit_dw").await.unwrap() {
                if show.imdb_id.as_deref() == Some("tt0436992") {
                    assert_eq!(show.tvdb_id.as_deref(), Some("78804"));
                    assert_eq!(show.release_year, Some(2005));
                    backfilled = true;
                    break;
                }
            }
        }
        assert!(
            backfilled,
            "JIT enrichment should backfill IMDb ID to SQLite"
        );

        // Verify lookup by IMDb ID finds the show
        let linked = engine.get_show_id_by_imdb("tt0436992").await.unwrap();
        assert_eq!(linked, Some("show_jit_dw".to_string()));

        server.abort();
    }
}

mod when_metadata_worker_processes_missing_posters {
    use super::*;

    #[tokio::test]
    async fn test_metadata_worker_missing_poster_replaces_none_with_null_bdd() {
        // BDD 3: GIVEN TMDB returns no poster WHEN the metadata worker processes the show
        // THEN it stores NULL instead of 'none' and the image downloader safely ignores it.
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("missing_poster_bdd.db");
        let engine = Arc::new(SqliteEngine::new(&db_path));
        engine.initialize().await.unwrap();

        let cache_dir = temp_dir.path().join("posters_missing");
        let image_store = Arc::new(LocalImageStore::new(&cache_dir));

        let app = Router::new().route(
            "/3/tv/{id}",
            get(|AxumPath(id): AxumPath<String>| async move {
                Json(serde_json::json!({
                    "id": id,
                    "overview": "Show with no poster artwork",
                    "first_air_date": "2021-01-01",
                    "poster_path": "none",
                    "external_ids": {
                        "imdb_id": "tt1234567",
                        "tvdb_id": null
                    }
                }))
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        engine
            .upsert_shows(&[ShowSearchResult {
                id: "show_no_poster_1".into(),
                title: "No Poster Show".into(),
                release_year: None,
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: Some(50.0),
                imdb_id: None,
                tvdb_id: None,
            }])
            .await
            .unwrap();

        let prefetcher = TmdbPrefetcher::new()
            .with_base_url(format!("http://{addr}/3"))
            .with_rate_limit_delay(Duration::ZERO);

        let outcome = prefetcher
            .prefetch_metadata(engine.as_ref(), 10)
            .await
            .unwrap();
        assert_eq!(outcome.shows_enriched, 1);

        // Verify stored poster_url is NULL in SQLite (not the magic string 'none')
        let pool = engine.pool().await.unwrap();
        let row: (Option<String>, i64, i64) = sqlx::query_as(
            "SELECT poster_url, poster_status, metadata_status FROM shows WHERE id = 'show_no_poster_1'"
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(row.0, None, "poster_url must be NULL in SQLite, not 'none'");
        assert_eq!(
            row.1, 2,
            "poster_status must be 2 (Unavailable) so image downloader ignores it and UI resolves to None"
        );
        assert_eq!(row.2, 1, "metadata_status must be 1");

        // Verify image downloader safely ignores shows without poster URLs
        let img_outcome = prefetcher
            .cache_remote_images(engine.as_ref(), image_store.as_ref(), 10)
            .await
            .unwrap();
        assert_eq!(img_outcome.shows_enriched, 0);

        server.abort();
    }
}

mod when_metadata_worker_processes_null_imdb_shows {
    use super::*;

    #[tokio::test]
    async fn test_metadata_worker_null_imdb_id_sets_metadata_cached_and_skips_subsequent_runs_bdd()
    {
        // BDD 4: GIVEN TMDB returns null for an IMDb ID WHEN the worker processes it
        // THEN the worker stores NULL, sets metadata_status to 1, and safely skips it on subsequent runs.
        // BDD 5: GIVEN a show in the database has an overview but metadata_status = 0 WHEN the backend starts
        // THEN the prefetch worker fetches it from TMDB to backfill the external IDs and sets the flag.
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("null_imdb_bdd.db");
        let engine = Arc::new(SqliteEngine::new(&db_path));
        engine.initialize().await.unwrap();

        let app = Router::new().route(
            "/3/tv/{id}",
            get(|AxumPath(id): AxumPath<String>| async move {
                Json(serde_json::json!({
                    "id": id,
                    "overview": "Show without IMDb ID",
                    "first_air_date": "2020-05-15",
                    "poster_path": null,
                    "external_ids": {
                        "imdb_id": null,
                        "tvdb_id": null
                    }
                }))
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // Show already has an overview, but metadata_status = 0 (BDD 5)
        engine
            .upsert_shows(&[ShowSearchResult {
                id: "show_with_overview".into(),
                title: "Overview Show".into(),
                release_year: Some(2020),
                overview: Some("Existing overview text".into()),
                poster_url: None,
                provider_ids: vec![],
                popularity: Some(40.0),
                imdb_id: None,
                tvdb_id: None,
            }])
            .await
            .unwrap();

        // get_shows_missing_metadata checks metadata_status = 0
        let missing_before = engine.get_shows_missing_metadata(10).await.unwrap();
        assert_eq!(missing_before.len(), 1);

        let prefetcher = TmdbPrefetcher::new()
            .with_base_url(format!("http://{addr}/3"))
            .with_rate_limit_delay(Duration::ZERO);

        // First run fetches from TMDB and sets metadata_status = 1 even with null IMDb ID
        let outcome1 = prefetcher
            .prefetch_metadata(engine.as_ref(), 10)
            .await
            .unwrap();
        assert_eq!(outcome1.shows_enriched, 1);

        let show = engine
            .get_show_by_id("show_with_overview")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(show.imdb_id, None);

        let pool = engine.pool().await.unwrap();
        let meta_flag: (i64,) =
            sqlx::query_as("SELECT metadata_status FROM shows WHERE id = 'show_with_overview'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(meta_flag.0, 1, "metadata_status must be 1");

        // Second run: show is skipped because metadata_status = 1 (BDD 4)
        let missing_after = engine.get_shows_missing_metadata(10).await.unwrap();
        assert_eq!(missing_after.len(), 0);

        let outcome2 = prefetcher
            .prefetch_metadata(engine.as_ref(), 10)
            .await
            .unwrap();
        assert_eq!(
            outcome2.shows_enriched, 0,
            "Show must be skipped on subsequent runs"
        );

        server.abort();
    }
}

mod when_linking_tmdb_prefetch_to_tvmaze_schedule {
    use super::*;

    #[tokio::test]
    async fn test_end_to_end_tmdb_prefetch_to_tvmaze_schedule_linking_bdd() {
        // BDD 6 & 7: GIVEN the TMDB prefetch worker enriches "Doctor Who" WHEN it queries /3/tv/{id}
        // THEN it extracts and saves the IMDB ID locally.
        // GIVEN TVMaze returns a schedule drop for "Doctor Who" with an IMDB ID WHEN the client processes it
        // THEN the client links the drop to the local TMDB show_id.
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("e2e_link_bdd.db");
        let engine = Arc::new(SqliteEngine::new(&db_path));
        engine.initialize().await.unwrap();

        // 1. Seed unhydrated Doctor Who in local catalog
        engine
            .upsert_shows(&[ShowSearchResult {
                id: "tmdb_dw_100".into(),
                title: "Doctor Who".into(),
                release_year: None,
                overview: None,
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: Some(99.0),
                imdb_id: None,
                tvdb_id: None,
            }])
            .await
            .unwrap();

        // 2. Mock TMDB API serving Doctor Who with external_ids
        let tmdb_app = Router::new().route(
            "/3/tv/tmdb_dw_100",
            get(|| async {
                Json(serde_json::json!({
                    "id": "tmdb_dw_100",
                    "overview": "The adventures of a Time Lord.",
                    "first_air_date": "2005-03-26",
                    "poster_path": "/dw.jpg",
                    "external_ids": {
                        "imdb_id": "tt0436992",
                        "tvdb_id": 78804
                    }
                }))
            }),
        );
        let tmdb_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tmdb_addr = tmdb_listener.local_addr().unwrap();
        let tmdb_server = tokio::spawn(async move {
            axum::serve(tmdb_listener, tmdb_app).await.unwrap();
        });

        let prefetcher = TmdbPrefetcher::new()
            .with_base_url(format!("http://{tmdb_addr}/3"))
            .with_rate_limit_delay(Duration::ZERO);

        // Enriches Doctor Who and saves IMDb ID locally
        let prefetch_outcome = prefetcher
            .prefetch_metadata(engine.as_ref(), 10)
            .await
            .unwrap();
        assert_eq!(prefetch_outcome.shows_enriched, 1);

        let local_dw = engine.get_show_by_id("tmdb_dw_100").await.unwrap().unwrap();
        assert_eq!(local_dw.imdb_id.as_deref(), Some("tt0436992"));

        // 3. Mock TVMaze API returning a schedule drop for Doctor Who with externals.imdb
        let tvmaze_app = Router::new().route(
            "/schedule",
            get(|| async {
                Json(serde_json::json!([
                    {
                        "id": 901,
                        "airdate": "2024-05-11",
                        "airtime": "19:00",
                        "show": {
                            "id": 501,
                            "name": "Doctor Who",
                            "network": { "id": 12, "name": "BBC One" },
                            "webChannel": null,
                            "externals": {
                                "imdb": "tt0436992"
                            }
                        }
                    }
                ]))
            }),
        );
        let tvmaze_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tvmaze_addr = tvmaze_listener.local_addr().unwrap();
        let tvmaze_server = tokio::spawn(async move {
            axum::serve(tvmaze_listener, tvmaze_app).await.unwrap();
        });

        let tvmaze_client = TvMazeClient::new()
            .with_base_url(format!("http://{tvmaze_addr}"))
            .with_catalog_store(engine.clone());

        let store = MockSubscriptionStore::new();
        let providers = store.get_all_providers("GB").await.unwrap();
        let schedule_items = tvmaze_client
            .fetch_schedule("GB", &providers, &store)
            .await
            .unwrap();

        assert_eq!(schedule_items.len(), 1);
        let drop_item = &schedule_items[0];
        assert_eq!(drop_item.show_title, "Doctor Who");
        assert_eq!(drop_item.network_name.as_deref(), Some("BBC One"));
        assert_eq!(drop_item.show_id.as_deref(), Some("tmdb_dw_100"));

        tmdb_server.abort();
        tvmaze_server.abort();
    }
}
