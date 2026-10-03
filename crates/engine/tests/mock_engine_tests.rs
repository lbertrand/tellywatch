use engine::mock::{MockCatalogStore, MockStorageEngine};
use engine::traits::{CatalogStore, ConfigStore, StorageEngine};
use engine::MockConfigStore;
use shared::models::{CatalogSyncMetadata, DbStatus, ShowSearchResult, SyncOutcome};
use shared::EngineError;

#[tokio::test]
async fn test_mock_storage_engine_default_behavior() {
    let engine = MockStorageEngine::new();
    assert!(!engine.is_initialized());
    assert!(engine.initialize().await.is_ok());
    assert!(engine.is_initialized());
    assert_eq!(engine.check_health().await.unwrap(), DbStatus::Connected);
}

#[tokio::test]
async fn test_mock_storage_engine_configurable_health() {
    let engine = MockStorageEngine::new().with_health_status(DbStatus::Disconnected);
    assert_eq!(engine.check_health().await.unwrap(), DbStatus::Disconnected);
}

#[tokio::test]
async fn test_mock_storage_engine_initialize_failure() {
    let engine = MockStorageEngine::new().with_initialize_failure(true);
    let result = engine.initialize().await;
    assert!(result.is_err());
    match result {
        Err(EngineError::DatabaseError(error_message)) => {
            assert_eq!(error_message, "Mock initialization failure")
        }
        _ => panic!("Expected EngineError::DatabaseError"),
    }
}

#[test]
fn test_mock_storage_engine_default_trait() {
    let engine = MockStorageEngine::default();
    assert!(!engine.is_initialized());
}

#[tokio::test]
async fn test_mock_storage_engine_clone_and_error_status() {
    let engine =
        MockStorageEngine::new().with_health_status(DbStatus::Error("disk corrupted".to_string()));
    let cloned = engine.clone();
    assert_eq!(
        cloned.check_health().await.unwrap(),
        DbStatus::Error("disk corrupted".to_string())
    );
    let debug_str = format!("{cloned:?}");
    assert!(debug_str.contains("MockStorageEngine"));
}

#[tokio::test]
async fn test_mock_storage_engine_success_initialization_flow() {
    let engine = MockStorageEngine::new()
        .with_initialize_failure(false)
        .with_health_status(DbStatus::Connected);
    assert!(!engine.is_initialized());
    assert!(engine.initialize().await.is_ok());
    assert!(engine.is_initialized());
}

#[tokio::test]
async fn test_mock_catalog_store_operations() {
    let store = MockCatalogStore::new();
    assert_eq!(store.get_catalog_stats().await.unwrap().total_shows, 0);
    assert!(store.get_sync_metadata().await.unwrap().is_none());

    let shows = vec![
        ShowSearchResult {
            id: "show_1".into(),
            title: "Doctor Who".into(),
            release_year: Some(2005),
            overview: Some("Time travel adventures".into()),
            poster_url: Some("https://example.com/poster.jpg".into()),
            provider_ids: vec!["bbc_iplayer".into()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
        ShowSearchResult {
            id: "show_2".into(),
            title: "Slow Horses".into(),
            release_year: Some(2022),
            overview: Some("MI5 slough house".into()),
            poster_url: None,
            provider_ids: vec!["apple_tv_plus".into()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        },
    ];

    store.upsert_shows(&shows).await.unwrap();
    let stats = store.get_catalog_stats().await.unwrap();
    assert_eq!(stats.total_shows, 2);

    let results = store.search_shows("doctor").await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].title, "Doctor Who");

    let results_overview = store.search_shows("slough").await.unwrap();
    assert_eq!(results_overview.len(), 1);
    assert_eq!(results_overview[0].title, "Slow Horses");

    let meta = CatalogSyncMetadata {
        last_synced_at: "2026-09-16T12:00:00Z".into(),
        outcome: SyncOutcome::Success,
        total_synced: 2,
    };
    store.set_sync_metadata(&meta).await.unwrap();

    let retrieved_meta = store.get_sync_metadata().await.unwrap().unwrap();
    assert_eq!(retrieved_meta.last_synced_at, "2026-09-16T12:00:00Z");
    assert_eq!(retrieved_meta.total_synced, 2);
    assert_eq!(retrieved_meta.outcome, SyncOutcome::Success);
}

#[tokio::test]
async fn test_mock_config_store_operations() {
    let store = MockConfigStore::new();
    assert_eq!(store.get_region().await.unwrap(), "GB");
    store.set_region("US").await.unwrap();
    assert_eq!(store.get_region().await.unwrap(), "US");

    assert_eq!(store.get_prefetch_concurrency().await.unwrap(), None);
    store.set_prefetch_concurrency(8).await.unwrap();
    assert_eq!(store.get_prefetch_concurrency().await.unwrap(), Some(8));

    let failing_get = MockConfigStore::new().with_get_failure(true);
    assert!(failing_get.get_prefetch_concurrency().await.is_err());
    assert!(failing_get.get_region().await.is_err());

    let failing_set = MockConfigStore::new().with_set_failure(true);
    assert!(failing_set.set_prefetch_concurrency(4).await.is_err());
    assert!(failing_set.set_region("FR").await.is_err());
}
