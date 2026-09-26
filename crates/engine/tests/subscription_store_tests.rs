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
