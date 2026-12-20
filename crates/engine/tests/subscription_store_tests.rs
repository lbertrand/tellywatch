use engine::sqlite::SqliteEngine;
use engine::traits::{ScheduleStore, SubscriptionStore};
use engine::StorageEngine;
use engine::{MockScheduleStore, MockSubscriptionStore};
use shared::models::EngineError;

#[tokio::test]
async fn test_migration_0002_creates_providers_and_subscriptions() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_migration.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let pool = engine.pool().await.expect("Pool should be present");

    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM all_providers")
        .fetch_one(&pool)
        .await
        .expect("Failed to query all_providers count");
    assert_eq!(count.0, 10);

    let providers = engine
        .get_all_providers("GB")
        .await
        .expect("Failed to get all providers");
    assert_eq!(providers.len(), 3);

    let bbc = providers
        .iter()
        .find(|p| p.id == "bbc_iplayer")
        .expect("BBC iPlayer missing");
    assert_eq!(bbc.name, "BBC iPlayer");
    assert_eq!(bbc.provider_type, "seeded");
    assert!(bbc.is_enabled);

    let itvx = providers
        .iter()
        .find(|p| p.id == "itvx")
        .expect("ITVX missing");
    assert_eq!(itvx.name, "ITVX");
    assert_eq!(itvx.provider_type, "seeded");
    assert!(itvx.is_enabled);

    let channel4 = providers
        .iter()
        .find(|p| p.id == "channel4")
        .expect("Channel 4 missing");
    assert_eq!(channel4.name, "Channel 4");
    assert_eq!(channel4.provider_type, "seeded");
    assert!(channel4.is_enabled);
}

#[tokio::test]
async fn test_update_subscriptions_and_is_enabled() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_update.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    assert!(engine.is_provider_enabled("bbc_iplayer").await.unwrap());
    assert!(engine.is_provider_enabled("itvx").await.unwrap());
    assert!(engine.is_provider_enabled("channel4").await.unwrap());

    // Update to only enable bbc_iplayer
    let enabled = vec!["bbc_iplayer".to_string()];
    engine
        .update_subscriptions(&enabled)
        .await
        .expect("Failed to update subscriptions");

    assert!(engine.is_provider_enabled("bbc_iplayer").await.unwrap());
    assert!(!engine.is_provider_enabled("itvx").await.unwrap());
    assert!(!engine.is_provider_enabled("channel4").await.unwrap());

    let all = engine.get_all_providers("GB").await.unwrap();
    let enabled_count = all.iter().filter(|p| p.is_enabled).count();
    assert_eq!(enabled_count, 1);
}

#[tokio::test]
async fn test_update_subscriptions_with_invalid_id_fails_and_preserves_state() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_invalid.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let initial = engine.get_all_providers("GB").await.unwrap();

    let invalid = vec!["hulu_us".to_string()];
    let result = engine.update_subscriptions(&invalid).await;
    assert!(result.is_err(), "Expected error for invalid provider ID");

    let after = engine.get_all_providers("GB").await.unwrap();
    assert_eq!(
        initial, after,
        "Database state should remain unchanged on error"
    );
}

#[tokio::test]
async fn test_get_all_providers_region_filtering() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_regions.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    // GB returns the 3 seeded providers
    let gb_providers = engine.get_all_providers("GB").await.unwrap();
    assert_eq!(gb_providers.len(), 3);

    // US has no providers linked yet
    let us_providers = engine.get_all_providers("US").await.unwrap();
    assert_eq!(us_providers.len(), 0);

    // Upsert a provider for US
    let us_p = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "15",
            "Hulu",
            Some("hulu"),
            "US",
        )
        .await
        .unwrap();

    assert_eq!(us_p.name, "Hulu");
    assert_eq!(us_p.provider_type, "dynamic");
    assert!(!us_p.is_enabled);

    // Now US returns 1 provider, GB still returns 3
    let us_providers_after = engine.get_all_providers("US").await.unwrap();
    assert_eq!(us_providers_after.len(), 1);
    assert_eq!(us_providers_after[0].id, us_p.id);

    let gb_providers_after = engine.get_all_providers("GB").await.unwrap();
    assert_eq!(gb_providers_after.len(), 3);
}

#[tokio::test]
async fn test_upsert_provider_existing_external_id_updates_row_without_new_id() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_upsert_existing.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    // TMDB 38 is pre-mapped to bbc_iplayer
    let updated = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "38",
            "BBC iPlayer HD",
            Some("bbc_iplayer_hd"),
            "GB",
        )
        .await
        .unwrap();

    assert_eq!(updated.id, "bbc_iplayer");
    assert_eq!(updated.name, "BBC iPlayer");
    assert_eq!(updated.provider_type, "seeded"); // Preserves seeded provenance
    assert!(updated.is_enabled); // Preserves subscription status

    let (raw_name,): (Option<String>,) = sqlx::query_as(
        "SELECT raw_name FROM provider_external_ids WHERE source = 'tmdb' AND external_id = '38'",
    )
    .fetch_one(&engine.pool().await.unwrap())
    .await
    .unwrap();
    assert_eq!(raw_name.as_deref(), Some("BBC iPlayer HD"));
}

#[tokio::test]
async fn test_upsert_provider_new_dynamic_uses_deterministic_slug() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_upsert_new.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    // TMDB 999 is unknown
    let new_provider = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "999",
            "New Streaming Service",
            Some("new_stream"),
            "GB",
        )
        .await
        .unwrap();

    assert_eq!(new_provider.id, "new_streaming_service");
    assert_eq!(new_provider.name, "New Streaming Service");
    assert_eq!(new_provider.provider_type, "dynamic");
    assert!(!new_provider.is_enabled); // Disabled by default

    // External ID can be looked up
    let resolved = engine
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::Tmdb, "999")
        .await
        .unwrap();
    assert_eq!(resolved, Some(new_provider.id));
}

#[tokio::test]
async fn test_tvmaze_external_id_resolution_and_caching() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_tvmaze.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    // Pre-mapped TVMaze network 12 (BBC One) resolves instantly to bbc_iplayer
    let resolved_12 = engine
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::TvMaze, "12")
        .await
        .unwrap();
    assert_eq!(resolved_12, Some("bbc_iplayer".to_string()));

    // Pre-mapped TVMaze network 35 (ITV1) resolves to itvx
    let resolved_35 = engine
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::TvMaze, "35")
        .await
        .unwrap();
    assert_eq!(resolved_35, Some("itvx".to_string()));

    // Cache a new TVMaze network mapping
    engine
        .cache_tvmaze_mapping("channel4", "9999")
        .await
        .unwrap();
    let resolved_new = engine
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::TvMaze, "9999")
        .await
        .unwrap();
    assert_eq!(resolved_new, Some("channel4".to_string()));
}

#[tokio::test]
async fn test_mock_subscription_store() {
    let mock = MockSubscriptionStore::new();
    let providers = mock.get_all_providers("GB").await.unwrap();
    assert_eq!(providers.len(), 3);

    assert!(mock.is_provider_enabled("bbc_iplayer").await.unwrap());
    assert!(mock.is_provider_enabled("itvx").await.unwrap());

    let updated = vec!["channel4".to_string()];
    mock.update_subscriptions(&updated).await.unwrap();

    assert!(mock.is_provider_enabled("channel4").await.unwrap());
    assert!(!mock.is_provider_enabled("bbc_iplayer").await.unwrap());

    let invalid = vec!["invalid".to_string()];
    assert!(mock.update_subscriptions(&invalid).await.is_err());
}

#[tokio::test]
async fn test_migration_0010_dynamic_providers_and_seeded_mappings() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_migration_0010.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let pool = engine.pool().await.expect("Pool should be present");

    // 1. All 10 canonical UK providers present in all_providers
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM all_providers")
        .fetch_one(&pool)
        .await
        .expect("Failed to query all_providers count");
    assert_eq!(count.0, 10);

    // 2. All 3 free-to-air providers transitioned to 'seeded'
    let seeded_rows: Vec<(String, String)> =
        sqlx::query_as("SELECT id, provider_type FROM all_providers WHERE provider_type = 'seeded' ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .expect("Failed to query providers");
    assert_eq!(seeded_rows.len(), 3);
    for (id, ptype) in &seeded_rows {
        assert_eq!(
            ptype, "seeded",
            "Provider {id} should have provider_type 'seeded'"
        );
    }

    // 3. provider_regions contains ('bbc_iplayer', 'GB'), ('itvx', 'GB'), ('channel4', 'GB')
    let region_rows: Vec<(String, String)> =
        sqlx::query_as("SELECT provider_id, region FROM provider_regions ORDER BY provider_id ASC")
            .fetch_all(&pool)
            .await
            .expect("Failed to query provider_regions");
    assert_eq!(region_rows.len(), 3);
    assert_eq!(region_rows[0], ("bbc_iplayer".into(), "GB".into()));
    assert_eq!(region_rows[1], ("channel4".into(), "GB".into()));
    assert_eq!(region_rows[2], ("itvx".into(), "GB".into()));

    // 4. TMDB mappings in provider_external_ids
    let tmdb_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT provider_id, external_id FROM provider_external_ids WHERE source = 'tmdb' ORDER BY provider_id ASC"
    )
    .fetch_all(&pool)
    .await
    .expect("Failed to query tmdb external IDs");
    assert_eq!(tmdb_rows.len(), 3);
    assert_eq!(tmdb_rows[0], ("bbc_iplayer".into(), "38".into()));
    assert_eq!(tmdb_rows[1], ("channel4".into(), "103".into()));
    assert_eq!(tmdb_rows[2], ("itvx".into(), "41".into()));

    // 5. TVMaze mappings in provider_external_ids
    // bbc_iplayer (12, 37, 40, 101, 26), itvx (35, 54), channel4 (45, 41, 46, 52)
    let tvmaze_bbc: Vec<(String,)> = sqlx::query_as(
        "SELECT external_id FROM provider_external_ids WHERE source = 'tvmaze' AND provider_id = 'bbc_iplayer' ORDER BY CAST(external_id AS INTEGER) ASC"
    )
    .fetch_all(&pool)
    .await
    .expect("Failed to query bbc tvmaze IDs");
    let bbc_ids: Vec<String> = tvmaze_bbc.into_iter().map(|(id,)| id).collect();
    assert_eq!(bbc_ids, vec!["12", "26", "37", "40", "101"]);

    let tvmaze_itvx: Vec<(String,)> = sqlx::query_as(
        "SELECT external_id FROM provider_external_ids WHERE source = 'tvmaze' AND provider_id = 'itvx' ORDER BY CAST(external_id AS INTEGER) ASC"
    )
    .fetch_all(&pool)
    .await
    .expect("Failed to query itvx tvmaze IDs");
    let itvx_ids: Vec<String> = tvmaze_itvx.into_iter().map(|(id,)| id).collect();
    assert_eq!(itvx_ids, vec!["35", "54"]);

    let tvmaze_c4: Vec<(String,)> = sqlx::query_as(
        "SELECT external_id FROM provider_external_ids WHERE source = 'tvmaze' AND provider_id = 'channel4' ORDER BY CAST(external_id AS INTEGER) ASC"
    )
    .fetch_all(&pool)
    .await
    .expect("Failed to query c4 tvmaze IDs");
    let c4_ids: Vec<String> = tvmaze_c4.into_iter().map(|(id,)| id).collect();
    assert_eq!(c4_ids, vec!["41", "45", "46", "52"]);
}

#[tokio::test]
async fn test_uninitialized_sqlite_engine_subscription_methods_return_connection_failed() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("uninit.db");
    let engine = SqliteEngine::new(&db_path);

    // Call all methods without initialize()
    match engine.get_all_providers("GB").await {
        Err(EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }

    match engine.update_subscriptions(&["bbc_iplayer".into()]).await {
        Err(EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }

    match engine.is_provider_enabled("bbc_iplayer").await {
        Err(EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }

    match engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "100",
            "Test",
            None,
            "GB",
        )
        .await
    {
        Err(EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }

    match engine
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::Tmdb, "100")
        .await
    {
        Err(EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }

    match engine.cache_tvmaze_mapping("bbc_iplayer", "123").await {
        Err(EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }

    match engine.get_filtered_schedule().await {
        Err(EngineError::ConnectionFailed(msg)) => {
            assert!(msg.contains("uninitialized"));
        }
        other => panic!("Expected ConnectionFailed, got {:?}", other),
    }
}

#[tokio::test]
async fn test_is_provider_enabled_missing_returns_not_found() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("not_found.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    let res = engine.is_provider_enabled("unknown_provider").await;
    match res {
        Err(EngineError::NotFound(msg)) => {
            assert!(msg.contains("unknown_provider"));
        }
        other => panic!("Expected NotFound, got {:?}", other),
    }
}

#[tokio::test]
async fn test_upsert_provider_existing_icon_slug_coalescing() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("icon_coalesce.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();

    // 1. Update existing provider (bbc_iplayer) with None icon_slug -> retains existing icon_slug
    let updated = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "38",
            "BBC iPlayer Plus",
            None,
            "GB",
        )
        .await
        .unwrap();
    assert_eq!(updated.name, "BBC iPlayer");
    assert_eq!(updated.icon_slug, Some("bbc_iplayer".to_string()));

    // 2. Update existing provider with new icon_slug -> overrides
    let updated2 = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "38",
            "BBC iPlayer Max",
            Some("bbc_max"),
            "GB",
        )
        .await
        .unwrap();
    assert_eq!(updated2.name, "BBC iPlayer");
    assert_eq!(updated2.icon_slug, Some("bbc_max".to_string()));
}

#[tokio::test]
async fn test_mock_subscription_and_schedule_store_full_coverage() {
    let mock = MockSubscriptionStore::default();

    // is_provider_enabled for existing and missing
    assert!(mock.is_provider_enabled("bbc_iplayer").await.unwrap());
    assert!(mock.is_provider_enabled("nonexistent").await.is_err());

    // find_provider_by_external_id for missing
    let missing = mock
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::Tmdb, "99999")
        .await
        .unwrap();
    assert_eq!(missing, None);

    // cache_tvmaze_mapping
    mock.cache_tvmaze_mapping("itvx", "5555").await.unwrap();
    let found = mock
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::TvMaze, "5555")
        .await
        .unwrap();
    assert_eq!(found, Some("itvx".to_string()));

    // upsert new dynamic provider
    let dyn_p = mock
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "777",
            "Dynamic Channel",
            Some("dyn_slug"),
            "GB",
        )
        .await
        .unwrap();
    assert_eq!(dyn_p.name, "Dynamic Channel");

    // upsert existing dynamic provider to trigger line 208-219 in mock/mod.rs
    let dyn_updated = mock
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "777",
            "Dynamic Channel Renamed",
            Some("dyn_slug_2"),
            "GB",
        )
        .await
        .unwrap();
    assert_eq!(dyn_updated.name, "Dynamic Channel Renamed");
    assert_eq!(dyn_updated.icon_slug, Some("dyn_slug_2".to_string()));

    // MockScheduleStore with_items and default
    let default_store = MockScheduleStore::default();
    assert!(default_store
        .get_filtered_schedule()
        .await
        .unwrap()
        .is_empty());

    let item = shared::models::ScheduleItem {
        id: "item1".to_string(),
        show_title: "Test".to_string(),
        episode_title: "Ep 1".to_string(),
        season_number: 1,
        episode_number: 1,
        air_date: "2026-10-02".to_string(),
        air_time: "20:00".to_string(),
        provider_id: "bbc_iplayer".to_string(),
        provider_name: "BBC iPlayer".to_string(),
        is_free_to_air: true,
        poster_url: None,
        deep_link: None,
        description: None,
        network_name: None,
        show_id: None,
    };
    let with_items_store = MockScheduleStore::with_items(vec![item]);
    let items = with_items_store.get_filtered_schedule().await.unwrap();
    assert_eq!(items.len(), 1);
}

#[tokio::test]
async fn test_migration_0013_purges_dynamic_uuids_and_reestablishes_canonical_slugs() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_migration_0013.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let pool = engine.pool().await.expect("Pool should be present");

    let expected_canonical_slugs = [
        "apple_tv_plus",
        "bbc_iplayer",
        "channel4",
        "disney_plus_uk",
        "itvx",
        "netflix_uk",
        "now_tv",
        "paramount_plus",
        "prime_video_uk",
        "sky_tv",
    ];

    for slug in expected_canonical_slugs {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT id, provider_type FROM all_providers WHERE id = ?")
                .bind(slug)
                .fetch_optional(&pool)
                .await
                .expect("Failed to query provider");
        assert!(
            row.is_some(),
            "Canonical slug '{slug}' must exist in all_providers"
        );
    }

    // Verify no UUID dynamic rows exist
    let uuid_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT id FROM all_providers WHERE provider_type = 'dynamic' OR length(id) = 36",
    )
    .fetch_all(&pool)
    .await
    .expect("Failed to query dynamic UUID providers");
    assert!(
        uuid_rows.is_empty(),
        "No dynamic UUID providers should remain after migration 0013"
    );
}

#[tokio::test]
async fn test_upsert_provider_paramount_plus_amazon_channel_attaches_to_canonical_slug() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_paramount_upsert.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();
    let pool = engine.pool().await.unwrap();

    let initial_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM all_providers")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Upsert raw TMDB provider "Paramount+ Amazon Channel" with ID 582
    let updated = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::Tmdb,
            "582",
            "Paramount+ Amazon Channel",
            None,
            "GB",
        )
        .await
        .unwrap();

    assert_eq!(updated.id, "paramount_plus");
    assert_eq!(updated.name, "Paramount+");

    // Must NOT insert duplicate row in all_providers
    let final_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM all_providers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        final_count.0, initial_count.0,
        "No duplicate row should be inserted into all_providers"
    );

    // External ID 582 must resolve to paramount_plus
    let resolved = engine
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::Tmdb, "582")
        .await
        .unwrap();
    assert_eq!(resolved, Some("paramount_plus".to_string()));
}

#[tokio::test]
async fn test_upsert_provider_tvmaze_webchannel_attaches_to_bbc_iplayer_without_duplicate() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_tvmaze_upsert.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();
    let pool = engine.pool().await.unwrap();

    let initial_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM all_providers")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Upsert TVMaze external ID "webchannel:26" for "BBC iPlayer"
    let updated = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::TvMaze,
            "webchannel:26",
            "BBC iPlayer",
            None,
            "GB",
        )
        .await
        .unwrap();

    assert_eq!(updated.id, "bbc_iplayer");
    assert_eq!(updated.name, "BBC iPlayer");

    // Must NOT insert duplicate row in all_providers
    let final_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM all_providers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        final_count.0, initial_count.0,
        "No duplicate row should be inserted into all_providers"
    );

    // External ID webchannel:26 must resolve to bbc_iplayer
    let resolved = engine
        .find_provider_by_external_id(
            engine::traits::ExternalProviderSource::TvMaze,
            "webchannel:26",
        )
        .await
        .unwrap();
    assert_eq!(resolved, Some("bbc_iplayer".to_string()));
}

mod when_ingesting_raw_tmdb_providers {
    use super::*;

    mod given_raw_tmdb_provider_paramount_plus_variant {
        use super::*;

        #[tokio::test]
        async fn then_persists_raw_variants_and_canonical_group() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_grouped_providers.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();
            let pool = engine.pool().await.unwrap();

            let raw_variant = engine::pure::RawProviderVariant::tmdb(
                "582",
                "Paramount+ Amazon Channel",
                Some(65),
            );
            let group = engine::pure::GroupedProvider {
                slug: "paramount_plus".to_string(),
                name: "Paramount+".to_string(),
                display_priority: 65,
                icon_slug: Some("paramount_plus".to_string()),
                raw_variants: vec![raw_variant],
            };

            let count = engine
                .upsert_grouped_providers(&[group], "GB")
                .await
                .unwrap();
            assert_eq!(count, 1);

            // Verify raw variant in provider_external_ids
            let row: (String, String, Option<String>, Option<i64>) = sqlx::query_as(
                "SELECT provider_id, external_id, raw_name, display_priority FROM provider_external_ids WHERE source = 'tmdb' AND external_id = '582'"
            )
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(row.0, "paramount_plus");
            assert_eq!(row.1, "582");
            assert_eq!(row.2.as_deref(), Some("Paramount+ Amazon Channel"));
            assert_eq!(row.3, Some(65));
        }
    }
}

mod when_ingesting_tvmaze_network_providers {
    use super::*;

    mod given_tvmaze_network_bbc_one {
        use super::*;

        #[tokio::test]
        async fn then_persists_raw_details_linked_to_bbc_iplayer() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_tvmaze_bbc_one.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();
            let pool = engine.pool().await.unwrap();

            // Ingest TVmaze variant "BBC One" with ID "12"
            let variant = engine::pure::RawProviderVariant::tvmaze("12", "BBC One", Some(1));
            let group = engine::pure::GroupedProvider {
                slug: "bbc_iplayer".to_string(),
                name: "BBC iPlayer".to_string(),
                display_priority: 1,
                icon_slug: Some("bbc_iplayer".to_string()),
                raw_variants: vec![variant],
            };

            let count = engine
                .upsert_grouped_providers(&[group], "GB")
                .await
                .unwrap();
            assert_eq!(count, 1);

            // Verify provider_external_ids has raw_name "BBC One" and links to bbc_iplayer
            let row: (String, String, Option<String>, Option<i64>) = sqlx::query_as(
                "SELECT provider_id, external_id, raw_name, display_priority FROM provider_external_ids WHERE source = 'tvmaze' AND external_id = '12'"
            )
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(row.0, "bbc_iplayer");
            assert_eq!(row.1, "12");
            assert_eq!(row.2.as_deref(), Some("BBC One"));
            assert_eq!(row.3, Some(1));

            // Verify all_providers canonical name remained "BBC iPlayer"
            let provider_row: (String, String) =
                sqlx::query_as("SELECT id, name FROM all_providers WHERE id = 'bbc_iplayer'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(provider_row.0, "bbc_iplayer");
            assert_eq!(provider_row.1, "BBC iPlayer");
        }
    }
}

mod when_storing_multiple_raw_variants_for_family {
    use super::*;

    mod given_multiple_raw_variants_for_provider_family {
        use super::*;

        #[tokio::test]
        async fn then_persists_single_canonical_row_with_min_priority() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_multiple_variants.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();
            let pool = engine.pool().await.unwrap();

            let variants = vec![
                engine::pure::RawProviderVariant::tmdb("10", "Acorn TV", Some(75)),
                engine::pure::RawProviderVariant::tmdb("11", "Acorn TV Amazon Channel", Some(35)),
                engine::pure::RawProviderVariant::tmdb("12", "Acorn TV on Apple TV", Some(50)),
            ];
            let groups = engine::pure::ProviderNormalizer::group_tmdb_providers(&variants);
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].display_priority, 35);

            let count = engine
                .upsert_grouped_providers(&groups, "GB")
                .await
                .unwrap();
            assert_eq!(count, 1);

            // Exactly one row in all_providers for acorn_tv
            let all_rows: Vec<(String, String)> =
                sqlx::query_as("SELECT id, name FROM all_providers WHERE id = 'acorn_tv'")
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            assert_eq!(all_rows.len(), 1);
            assert_eq!(all_rows[0].0, "acorn_tv");
            assert_eq!(all_rows[0].1, "Acorn TV");

            // All three raw variants preserved in provider_external_ids
            let ext_rows: Vec<(String, String, Option<String>, Option<i64>)> = sqlx::query_as(
                "SELECT provider_id, external_id, raw_name, display_priority FROM provider_external_ids WHERE provider_id = 'acorn_tv' ORDER BY external_id ASC"
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            assert_eq!(ext_rows.len(), 3);
            assert_eq!(ext_rows[0].1, "10");
            assert_eq!(ext_rows[0].2.as_deref(), Some("Acorn TV"));
            assert_eq!(ext_rows[0].3, Some(75));

            assert_eq!(ext_rows[1].1, "11");
            assert_eq!(ext_rows[1].2.as_deref(), Some("Acorn TV Amazon Channel"));
            assert_eq!(ext_rows[1].3, Some(35));

            assert_eq!(ext_rows[2].1, "12");
            assert_eq!(ext_rows[2].2.as_deref(), Some("Acorn TV on Apple TV"));
            assert_eq!(ext_rows[2].3, Some(50));
        }
    }
}

mod when_unconfigured_tmdb_environment_initializes {
    use super::*;

    mod given_unconfigured_tmdb_environment {
        use super::*;

        #[tokio::test]
        async fn then_retains_seeded_uk_broadcasters_under_50_priority() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_unconfigured_tmdb.db");
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            let providers = engine.get_all_providers("GB").await.unwrap();
            assert!(!providers.is_empty());

            let bbc = providers
                .iter()
                .find(|p| p.id == "bbc_iplayer")
                .expect("bbc_iplayer missing");
            let itvx = providers
                .iter()
                .find(|p| p.id == "itvx")
                .expect("itvx missing");
            let channel4 = providers
                .iter()
                .find(|p| p.id == "channel4")
                .expect("channel4 missing");

            assert!(
                bbc.display_priority < 50,
                "BBC priority must be < 50, got {}",
                bbc.display_priority
            );
            assert!(
                itvx.display_priority < 50,
                "ITVX priority must be < 50, got {}",
                itvx.display_priority
            );
            assert!(
                channel4.display_priority < 50,
                "Channel 4 priority must be < 50, got {}",
                channel4.display_priority
            );

            assert_eq!(bbc.display_priority, 1);
            assert_eq!(itvx.display_priority, 2);
            assert_eq!(channel4.display_priority, 3);
        }
    }
}

mod when_synchronizing_canonical_provider_names {
    use super::*;

    #[tokio::test]
    async fn given_existing_provider_record_with_ad_suffix_then_updates_canonical_title() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_canonical_sync.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();
        let pool = engine.pool().await.unwrap();

        // Simulate an existing provider in all_providers with an ad-suffix name (e.g. from prior ingestion)
        sqlx::query(
            "UPDATE all_providers SET name = 'Netflix Standard with Ads' WHERE id = 'netflix_uk'",
        )
        .execute(&pool)
        .await
        .unwrap();

        // Ingest grouped provider with canonical title "Netflix UK"
        let group = engine::pure::GroupedProvider {
            slug: "netflix_uk".to_string(),
            name: "Netflix UK".to_string(),
            display_priority: 5,
            icon_slug: Some("netflix_uk".to_string()),
            raw_variants: vec![
                engine::pure::RawProviderVariant::tmdb("8", "Netflix", Some(5)),
                engine::pure::RawProviderVariant::tmdb(
                    "1796",
                    "Netflix Standard with Ads",
                    Some(10),
                ),
            ],
        };

        engine
            .upsert_grouped_providers(&[group], "GB")
            .await
            .unwrap();

        // Verify the title in all_providers is synchronized to canonical "Netflix UK"
        let row: (String, String) =
            sqlx::query_as("SELECT id, name FROM all_providers WHERE id = 'netflix_uk'")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(row.0, "netflix_uk");
        assert_eq!(row.1, "Netflix UK");
    }
}

mod when_inspecting_default_subscription_state {
    use super::*;

    #[tokio::test]
    async fn given_unconfigured_providers_then_fta_enabled_and_paid_disabled() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_defaults.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.unwrap();

        let pool = engine.pool().await.unwrap();
        for id in [
            "sky_tv",
            "netflix_uk",
            "disney_plus_uk",
            "apple_tv_plus",
            "prime_video_uk",
            "now_tv",
            "paramount_plus",
        ] {
            sqlx::query(
                "INSERT OR IGNORE INTO provider_regions (provider_id, region) VALUES (?, 'GB')",
            )
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        }

        let providers = engine.get_all_providers("GB").await.unwrap();

        // Free-to-air providers MUST have is_enabled = true
        let fta_ids = ["bbc_iplayer", "itvx", "channel4"];
        for fta_id in fta_ids {
            let p = providers.iter().find(|p| p.id == fta_id).unwrap();
            assert!(
                p.is_enabled,
                "FTA provider {fta_id} should be enabled by default"
            );
            assert!(engine.is_provider_enabled(fta_id).await.unwrap());
        }

        // Paid subscription providers MUST have is_enabled = false
        let paid_ids = [
            "sky_tv",
            "netflix_uk",
            "disney_plus_uk",
            "apple_tv_plus",
            "prime_video_uk",
            "now_tv",
            "paramount_plus",
        ];
        for paid_id in paid_ids {
            let p = providers.iter().find(|p| p.id == paid_id).unwrap();
            assert!(
                !p.is_enabled,
                "Paid subscription {paid_id} should be disabled by default"
            );
            assert!(!engine.is_provider_enabled(paid_id).await.unwrap());
        }
    }

    #[tokio::test]
    async fn given_user_explicitly_toggles_paid_service_then_choice_persists_across_restart() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_persist.db");

        // Session 1: initialize and toggle netflix_uk on
        {
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();
            let pool = engine.pool().await.unwrap();
            sqlx::query(
                "INSERT OR IGNORE INTO provider_regions (provider_id, region) VALUES ('netflix_uk', 'GB')",
            )
            .execute(&pool)
            .await
            .unwrap();

            assert!(!engine.is_provider_enabled("netflix_uk").await.unwrap());

            // User enables bbc_iplayer and netflix_uk
            engine
                .update_subscriptions(&["bbc_iplayer".to_string(), "netflix_uk".to_string()])
                .await
                .unwrap();

            assert!(engine.is_provider_enabled("netflix_uk").await.unwrap());
            assert!(engine.is_provider_enabled("bbc_iplayer").await.unwrap());
        }

        // Session 2: restart application with new engine instance pointing to same db
        {
            let engine = SqliteEngine::new(&db_path);
            engine.initialize().await.unwrap();

            assert!(
                engine.is_provider_enabled("netflix_uk").await.unwrap(),
                "Explicitly enabled paid service must persist across restart"
            );
            assert!(
                engine.is_provider_enabled("bbc_iplayer").await.unwrap(),
                "Explicitly enabled FTA service must persist across restart"
            );
            assert!(
                !engine.is_provider_enabled("itvx").await.unwrap(),
                "Unselected FTA service must remain disabled across restart"
            );
        }
    }
}

mod when_migrating_database_schema_to_0015 {
    use super::*;

    #[tokio::test]
    async fn given_schema_after_migration_0015_when_inspecting_all_providers_columns_then_display_priority_is_dropped(
    ) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_migration_0015.db");
        let engine = SqliteEngine::new(&db_path);

        engine
            .initialize()
            .await
            .expect("Failed to initialize engine");

        let pool = engine.pool().await.expect("Pool should be present");

        let columns: Vec<(i64, String, String, i64, Option<String>, i64)> =
            sqlx::query_as("PRAGMA table_info(all_providers)")
                .fetch_all(&pool)
                .await
                .expect("Failed to query PRAGMA table_info");

        let column_names: Vec<String> = columns
            .into_iter()
            .map(|(_, name, _, _, _, _)| name)
            .collect();
        assert!(
            !column_names.contains(&"display_priority".to_string()),
            "display_priority column should no longer exist in all_providers, found columns: {:?}",
            column_names
        );
    }
}

mod when_querying_providers_ordered_alphabetically {
    use super::*;

    #[tokio::test]
    async fn given_providers_with_mixed_casing_when_querying_all_providers_then_ordered_alphabetically_case_insensitive(
    ) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_order.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.expect("Initialize failed");
        let pool = engine.pool().await.expect("Pool should be present");

        sqlx::query("INSERT INTO all_providers (id, name, provider_type) VALUES ('zeta_tv', 'zeta TV', 'dynamic')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO provider_regions (provider_id, region) VALUES ('zeta_tv', 'GB')")
            .execute(&pool)
            .await
            .unwrap();

        sqlx::query("INSERT INTO all_providers (id, name, provider_type) VALUES ('alpha_tv', 'Alpha TV', 'dynamic')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO provider_regions (provider_id, region) VALUES ('alpha_tv', 'GB')")
            .execute(&pool)
            .await
            .unwrap();

        sqlx::query("INSERT INTO all_providers (id, name, provider_type) VALUES ('beta_tv', 'beta TV', 'dynamic')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO provider_regions (provider_id, region) VALUES ('beta_tv', 'GB')")
            .execute(&pool)
            .await
            .unwrap();

        let providers = engine.get_all_providers("GB").await.unwrap();
        let names: Vec<String> = providers.into_iter().map(|p| p.name).collect();

        assert!(!names.is_empty());
        let mut sorted_names = names.clone();
        sorted_names.sort_by_key(|a| a.to_lowercase());
        assert_eq!(names, sorted_names);
    }

    #[tokio::test]
    async fn given_providers_with_special_characters_or_leading_punctuation_when_querying_all_providers_then_ordered_predictably(
    ) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("test_order_special.db");
        let engine = SqliteEngine::new(&db_path);
        engine.initialize().await.expect("Initialize failed");
        let pool = engine.pool().await.expect("Pool should be present");

        sqlx::query("INSERT INTO all_providers (id, name, provider_type) VALUES ('docsville', 'Docsville!', 'dynamic')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO provider_regions (provider_id, region) VALUES ('docsville', 'GB')",
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query("INSERT INTO all_providers (id, name, provider_type) VALUES ('at_tv', '@TV', 'dynamic')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO provider_regions (provider_id, region) VALUES ('at_tv', 'GB')")
            .execute(&pool)
            .await
            .unwrap();

        sqlx::query("INSERT INTO all_providers (id, name, provider_type) VALUES ('7plus', '7plus', 'dynamic')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO provider_regions (provider_id, region) VALUES ('7plus', 'GB')")
            .execute(&pool)
            .await
            .unwrap();

        let providers = engine.get_all_providers("GB").await.unwrap();
        let names: Vec<String> = providers
            .into_iter()
            .map(|p| p.name)
            .filter(|n| n == "Docsville!" || n == "@TV" || n == "7plus")
            .collect();

        assert_eq!(
            names,
            vec![
                "7plus".to_string(),
                "@TV".to_string(),
                "Docsville!".to_string()
            ]
        );
    }
}

#[tokio::test]
async fn test_upsert_provider_rehomes_legacy_uuid_to_canonical_slug() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_rehome_uuid.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();
    let pool = engine.pool().await.unwrap();

    let legacy_uuid = "be4ef704-ff29-4b6c-88b1-8dc73cd06480";
    sqlx::query(
        "INSERT INTO all_providers (id, name, provider_type) VALUES (?, 'Sky One', 'dynamic')",
    )
    .bind(legacy_uuid)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO user_subscriptions (provider_id, is_enabled) VALUES (?, 1)")
        .bind(legacy_uuid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO provider_regions (provider_id, region) VALUES (?, 'GB')")
        .bind(legacy_uuid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO provider_external_ids (provider_id, source, external_id, raw_name) VALUES (?, 'tvmaze', '1848', 'Sky One')",
    )
    .bind(legacy_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let updated = engine
        .upsert_provider_with_external_id(
            engine::traits::ExternalProviderSource::TvMaze,
            "1848",
            "Sky One",
            None,
            "GB",
        )
        .await
        .unwrap();

    assert_eq!(updated.id, "sky_tv");
    assert_eq!(updated.name, "Sky TV");
    assert!(updated.is_enabled);

    let resolved = engine
        .find_provider_by_external_id(engine::traits::ExternalProviderSource::TvMaze, "1848")
        .await
        .unwrap();
    assert_eq!(resolved.as_deref(), Some("sky_tv"));

    let old_row: Option<(String,)> = sqlx::query_as("SELECT id FROM all_providers WHERE id = ?")
        .bind(legacy_uuid)
        .fetch_optional(&pool)
        .await
        .unwrap();
    assert!(old_row.is_none(), "Legacy UUID row should be removed");
}

#[tokio::test]
async fn test_migration_0038_rehomes_legacy_providers_and_purges_orphaned_uuids() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_migration_0038.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.unwrap();
    let pool = engine.pool().await.unwrap();

    // Seed shows referenced by show_providers / season_providers
    sqlx::query(
        "INSERT INTO shows (id, title) VALUES ('s1', 'Test Show 1'), ('s2', 'Test Show 2')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let legacy_providers = [
        ("5", "5", 1),
        ("708dd821-7ca9-4707-88cf-67debfd09b5c", "5", 0),
        ("8d836af3-d410-4a31-851e-9c5566a8b90a", "More4", 1),
        ("be4ef704-ff29-4b6c-88b1-8dc73cd06480", "Sky One", 1),
        ("1549621c-32f7-4910-a67d-8aa74f8cecaf", "Sky History", 0),
        ("e98645a4-dd15-458e-a5a9-4b1bf757b2a8", "BBC Alba", 0),
        ("stv_player", "STV Player", 0),
        ("netflix_kids", "Netflix Kids", 0),
        ("acorntv", "AcornTV", 0),
        ("curiositystream", "CuriosityStream", 0),
        ("c64327f6-ce60-4bb1-ac96-fb98bbe6a91c", "U&alibi", 1),
        ("946bcea7-e60e-4c55-891e-d6aeded1512d", "U&GOLD", 1),
        ("561d395c-caa0-4f45-8ffe-0f36e0fa2e79", "U&W", 1),
        ("f2330c7f-28ec-4377-a295-d2eab95fb47c", "U&Yesterday", 1),
        ("amazon_video", "Amazon Video", 0),
        ("11111111-1111-4111-8111-111111111111", "Orphaned UUID", 0),
    ];

    for (id, name, enabled) in legacy_providers {
        sqlx::query("INSERT OR IGNORE INTO all_providers (id, name, provider_type) VALUES (?, ?, 'dynamic')")
            .bind(id)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled) VALUES (?, ?)",
        )
        .bind(id)
        .bind(enabled)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT OR IGNORE INTO provider_regions (provider_id, region) VALUES (?, 'GB')",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    }

    sqlx::query("INSERT INTO provider_external_ids (provider_id, source, external_id, raw_name) VALUES ('708dd821-7ca9-4707-88cf-67debfd09b5c', 'tvmaze', '135', '5'), ('8d836af3-d410-4a31-851e-9c5566a8b90a', 'tvmaze', '548', 'More4'), ('be4ef704-ff29-4b6c-88b1-8dc73cd06480', 'tvmaze', '1848', 'Sky One')")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO schedule_items (id, show_title, episode_title, season_number, episode_number, air_date, air_time, provider_id, is_free_to_air) VALUES ('sch_5', 'Show 5', 'Ep 1', 1, 1, '2026-12-02', '21:00', '708dd821-7ca9-4707-88cf-67debfd09b5c', 0), ('sch_more4', 'Show M4', 'Ep 1', 1, 1, '2026-12-02', '21:00', '8d836af3-d410-4a31-851e-9c5566a8b90a', 0), ('sch_sky', 'Show Sky', 'Ep 1', 1, 1, '2026-12-02', '21:00', 'be4ef704-ff29-4b6c-88b1-8dc73cd06480', 0)")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO show_providers (show_id, provider_id, provider_name, region) VALUES ('s1', '5', '5', 'GB'), ('s1', 'amazon_video', 'Amazon Video', 'GB'), ('s2', 'stv_player', 'STV Player', 'GB'), ('s2', 'netflix_kids', 'Netflix Kids', 'GB')")
        .execute(&pool)
        .await
        .unwrap();

    let migration_sql =
        include_str!("../migrations/0038_normalize_uk_providers_and_cleanup_uuids.sql");
    sqlx::raw_sql(migration_sql).execute(&pool).await.unwrap();

    // Check channel5 consolidation & enabled preservation
    let (ch5_enabled,): (i64,) =
        sqlx::query_as("SELECT is_enabled FROM user_subscriptions WHERE provider_id = 'channel5'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ch5_enabled, 1);

    let (sch5_pid, sch5_fta): (String, i64) =
        sqlx::query_as("SELECT provider_id, is_free_to_air FROM schedule_items WHERE id = 'sch_5'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(sch5_pid, "channel5");
    assert_eq!(sch5_fta, 1);

    let (sch_m4_pid, sch_m4_fta): (String, i64) = sqlx::query_as(
        "SELECT provider_id, is_free_to_air FROM schedule_items WHERE id = 'sch_more4'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sch_m4_pid, "channel4");
    assert_eq!(sch_m4_fta, 1);

    let (sch_sky_pid,): (String,) =
        sqlx::query_as("SELECT provider_id FROM schedule_items WHERE id = 'sch_sky'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(sch_sky_pid, "sky_tv");

    // Check show_providers re-homing & amazon_video removal
    let s1_providers: Vec<(String,)> =
        sqlx::query_as("SELECT provider_id FROM show_providers WHERE show_id = 's1'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(s1_providers, vec![("channel5".to_string(),)]);

    let s2_providers: Vec<(String,)> = sqlx::query_as(
        "SELECT provider_id FROM show_providers WHERE show_id = 's2' ORDER BY provider_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        s2_providers,
        vec![("itvx".to_string(),), ("netflix_uk".to_string(),)]
    );

    // Check uktv_play, acorn_tv, curiosity_stream, and orphan UUID removal
    let remaining_ids: Vec<(String,)> = sqlx::query_as(
        "SELECT id FROM all_providers WHERE id IN ('uktv_play', 'acorn_tv', 'curiosity_stream', 'amazon_video', '11111111-1111-4111-8111-111111111111', '5', 'stv_player', 'netflix_kids', 'acorntv', 'curiositystream', '708dd821-7ca9-4707-88cf-67debfd09b5c') ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        remaining_ids,
        vec![
            ("acorn_tv".to_string(),),
            ("curiosity_stream".to_string(),),
            ("uktv_play".to_string(),),
        ]
    );
}

#[tokio::test]
async fn test_concurrent_upsert_provider_with_external_id_no_db_locked() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("concurrent_upsert.db");
    let engine = std::sync::Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let mut handles = Vec::new();
    for worker_idx in 0..8usize {
        let engine = std::sync::Arc::clone(&engine);
        handles.push(tokio::spawn(async move {
            for iter in 0..5usize {
                let ext_id = format!("tvmaze-{}", (worker_idx + iter) % 6);
                let name = format!("Concurrent Channel {}", (worker_idx + iter) % 6);
                engine
                    .upsert_provider_with_external_id(
                        engine::traits::ExternalProviderSource::TvMaze,
                        &ext_id,
                        &name,
                        None,
                        "GB",
                    )
                    .await
                    .expect("concurrent upsert should not fail with database is locked");
            }
        }));
    }

    for handle in handles {
        handle.await.unwrap();
    }
}
