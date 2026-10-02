use engine::sqlite::SqliteEngine;
use engine::traits::SubscriptionStore;
use engine::MockSubscriptionStore;
use engine::StorageEngine;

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
    assert_eq!(count.0, 3);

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
    assert_eq!(updated.name, "BBC iPlayer HD");
    assert_eq!(updated.provider_type, "seeded"); // Preserves seeded provenance
    assert!(updated.is_enabled); // Preserves subscription status
}

#[tokio::test]
async fn test_upsert_provider_new_dynamic_generates_v4_uuid() {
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

    // ID is a valid v4 UUID
    let parsed_uuid = uuid::Uuid::parse_str(&new_provider.id);
    assert!(
        parsed_uuid.is_ok(),
        "ID should be a valid UUID: {}",
        new_provider.id
    );
    assert_eq!(parsed_uuid.unwrap().get_version_num(), 4);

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

    // 1. Static subscriptions purged, only 3 seeded providers remain in all_providers
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM all_providers")
        .fetch_one(&pool)
        .await
        .expect("Failed to query all_providers count");
    assert_eq!(count.0, 3);

    // 2. All 3 providers transitioned to 'seeded'
    let seeded_rows: Vec<(String, String)> =
        sqlx::query_as("SELECT id, provider_type FROM all_providers ORDER BY id ASC")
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
