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
    assert_eq!(count.0, 10);

    let providers = engine
        .get_all_providers()
        .await
        .expect("Failed to get all providers");
    assert_eq!(providers.len(), 10);

    let bbc = providers
        .iter()
        .find(|p| p.id == "bbc_iplayer")
        .expect("BBC iPlayer missing");
    assert_eq!(bbc.name, "BBC iPlayer");
    assert_eq!(bbc.provider_type, "free_to_air");
    assert!(bbc.is_enabled);

    let netflix = providers
        .iter()
        .find(|p| p.id == "netflix_uk")
        .expect("Netflix UK missing");
    assert_eq!(netflix.name, "Netflix UK");
    assert_eq!(netflix.provider_type, "subscription");
    assert!(netflix.is_enabled);

    let paramount = providers
        .iter()
        .find(|p| p.id == "paramount_plus")
        .expect("Paramount+ missing");
    assert_eq!(paramount.name, "Paramount+");
    assert_eq!(paramount.provider_type, "subscription");
    assert!(paramount.is_enabled);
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
    let seeded_rows: Vec<(String, String)> = sqlx::query_as("SELECT id, provider_type FROM all_providers ORDER BY id ASC")
        .fetch_all(&pool)
        .await
        .expect("Failed to query providers");
    assert_eq!(seeded_rows.len(), 3);
    for (id, ptype) in &seeded_rows {
        assert_eq!(ptype, "seeded", "Provider {id} should have provider_type 'seeded'");
    }

    // 3. provider_regions contains ('bbc_iplayer', 'GB'), ('itvx', 'GB'), ('channel4', 'GB')
    let region_rows: Vec<(String, String)> = sqlx::query_as("SELECT provider_id, region FROM provider_regions ORDER BY provider_id ASC")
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
async fn test_update_subscriptions_and_is_enabled() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_update.db");
    let engine = SqliteEngine::new(&db_path);

    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    assert!(engine.is_provider_enabled("bbc_iplayer").await.unwrap());
    assert!(engine.is_provider_enabled("netflix_uk").await.unwrap());

    // Update to only enable bbc_iplayer and itvx
    let enabled = vec!["bbc_iplayer".to_string(), "itvx".to_string()];
    engine
        .update_subscriptions(&enabled)
        .await
        .expect("Failed to update subscriptions");

    assert!(engine.is_provider_enabled("bbc_iplayer").await.unwrap());
    assert!(engine.is_provider_enabled("itvx").await.unwrap());
    assert!(!engine.is_provider_enabled("netflix_uk").await.unwrap());
    assert!(!engine.is_provider_enabled("sky_tv").await.unwrap());

    let all = engine.get_all_providers().await.unwrap();
    let enabled_count = all.iter().filter(|p| p.is_enabled).count();
    assert_eq!(enabled_count, 2);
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

    let initial = engine.get_all_providers().await.unwrap();

    let invalid = vec!["hulu_us".to_string()];
    let result = engine.update_subscriptions(&invalid).await;
    assert!(result.is_err(), "Expected error for invalid provider ID");

    let after = engine.get_all_providers().await.unwrap();
    assert_eq!(
        initial, after,
        "Database state should remain unchanged on error"
    );
}

#[tokio::test]
async fn test_mock_subscription_store() {
    let mock = MockSubscriptionStore::new();
    let providers = mock.get_all_providers().await.unwrap();
    assert_eq!(providers.len(), 10);

    assert!(mock.is_provider_enabled("bbc_iplayer").await.unwrap());
    assert!(mock.is_provider_enabled("paramount_plus").await.unwrap());

    let updated = vec!["channel4".to_string()];
    mock.update_subscriptions(&updated).await.unwrap();

    assert!(mock.is_provider_enabled("channel4").await.unwrap());
    assert!(!mock.is_provider_enabled("bbc_iplayer").await.unwrap());

    let invalid = vec!["invalid".to_string()];
    assert!(mock.update_subscriptions(&invalid).await.is_err());
}
