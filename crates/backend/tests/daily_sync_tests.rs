use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use backend::{
    spawn_daily_sync_runner, spawn_daily_sync_runner_with_initial_delay, DailySyncCoordinator,
    DailySyncService,
};
use engine::traits::ShowDetailStore;
use engine::{
    MockCatalogStore, MockShowDetailStore, MockTmdbSeeder, SqliteEngine, TrendingProvider,
};
use shared::models::{EngineError, SyncOutcome};

struct MockChangesClient {
    changed_ids: Vec<String>,
}

#[async_trait::async_trait]
impl engine::traits::TmdbChangesProvider for MockChangesClient {
    async fn fetch_changed_show_ids(
        &self,
        _start_date: &str,
        _end_date: &str,
    ) -> Result<Vec<String>, EngineError> {
        Ok(self.changed_ids.clone())
    }
}

struct MockMetadataProvider {
    calls: std::sync::atomic::AtomicUsize,
}

#[async_trait::async_trait]
impl engine::traits::MetadataProvider for MockMetadataProvider {
    async fn fetch_streaming_schedule(
        &self,
        _api_key: &str,
        _providers: &[String],
    ) -> Result<Vec<shared::models::ScheduleItem>, EngineError> {
        Ok(Vec::new())
    }

    async fn fetch_available_providers(
        &self,
        _api_key: &str,
        _region: &str,
    ) -> Result<Vec<engine::shell::TmdbWatchProvider>, EngineError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(vec![engine::shell::TmdbWatchProvider {
            provider_id: 10,
            provider_name: "Test Stream".to_string(),
            display_priority: Some(1),
            logo_path: None,
        }])
    }
}

fn create_test_engine() -> (Arc<SqliteEngine>, tempfile::NamedTempFile) {
    let temp_file = tempfile::NamedTempFile::new().expect("temp file creation");
    let engine = Arc::new(SqliteEngine::new(temp_file.path()));
    (engine, temp_file)
}

#[tokio::test]
async fn daily_sync_executes_all_three_tasks_and_updates_shared_timestamp() {
    let seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Success));
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(MockChangesClient {
        changed_ids: vec!["1001".to_string(), "1002".to_string()],
    });
    let trending_provider = Arc::new(TrendingProvider::new());
    let (engine, _temp) = create_test_engine();

    let (sync_service, _trigger_rx) = DailySyncService::new(
        seeder.clone(),
        catalog_store.clone(),
        detail_store.clone(),
        changes_provider,
        trending_provider,
        engine,
    );

    // Initial state: seeder call count is 0
    assert_eq!(seeder.call_count(), 0);

    // Run sync pipeline
    let outcome = sync_service.run_sync_pipeline(false).await.unwrap();
    assert_eq!(outcome, SyncOutcome::Success);

    // 1. Task 1 (seeder) ran
    assert_eq!(seeder.call_count(), 1);

    // 2. Task 2 (delta sweeper) marked changed shows stale
    let needing = detail_store.get_shows_needing_update(10).await.unwrap();
    assert_eq!(needing.len(), 2);
    assert!(needing.contains(&"1001".to_string()));
    assert!(needing.contains(&"1002".to_string()));

    // 3. Shared timestamp was recorded
    let sweep_ts = detail_store.get_last_delta_sweep_at().await.unwrap();
    assert!(sweep_ts.is_some());
}

#[tokio::test]
async fn daily_sync_runner_triggers_at_startup_and_retriggers_on_interval() {
    let seeder = Arc::new(MockTmdbSeeder::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(MockChangesClient {
        changed_ids: Vec::new(),
    });
    let trending_provider = Arc::new(TrendingProvider::new());
    let (engine, _temp) = create_test_engine();

    let (sync_service, trigger_rx) = DailySyncService::new(
        seeder.clone(),
        catalog_store,
        detail_store,
        changes_provider,
        trending_provider,
        engine,
    );
    let sync_service = Arc::new(sync_service);

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handle = spawn_daily_sync_runner(
        sync_service,
        Duration::from_millis(50),
        trigger_rx,
        shutdown_rx,
    );

    // 1. Startup execution: runs immediately
    tokio::time::sleep(Duration::from_millis(25)).await;
    assert!(seeder.call_count() >= 1);

    // 2. Interval tick execution: runs again
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(seeder.call_count() >= 2);

    // 3. Graceful shutdown stops loop
    let _ = shutdown_tx.send(true);
    let outcome = tokio::time::timeout(Duration::from_millis(200), handle).await;
    assert!(outcome.is_ok());
}

#[tokio::test]
async fn manual_trigger_executes_force_sync_and_resets_interval_timer() {
    let seeder = Arc::new(MockTmdbSeeder::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(MockChangesClient {
        changed_ids: Vec::new(),
    });
    let trending_provider = Arc::new(TrendingProvider::new());
    let (engine, _temp) = create_test_engine();

    let (sync_service, trigger_rx) = DailySyncService::new(
        seeder.clone(),
        catalog_store,
        detail_store,
        changes_provider,
        trending_provider,
        engine,
    );
    let sync_service = Arc::new(sync_service);

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    // Interval is relatively long (500ms)
    let handle = spawn_daily_sync_runner(
        sync_service.clone(),
        Duration::from_millis(500),
        trigger_rx,
        shutdown_rx,
    );

    // Startup sync finishes
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(seeder.call_count(), 1);
    assert!(!seeder.last_force()); // startup was force=false

    // Trigger manual sync via DailySyncCoordinator trait
    let outcome = sync_service.trigger_manual_sync().await.unwrap();
    assert_eq!(outcome, SyncOutcome::Success);
    assert_eq!(seeder.call_count(), 2);
    assert!(seeder.last_force()); // manual trigger was force=true

    // Timer was reset; at 100ms from manual sync, it should NOT have fired again yet
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(seeder.call_count(), 2);

    // Shutdown
    let _ = shutdown_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_millis(200), handle).await;
}

#[tokio::test]
async fn daily_sync_prevents_concurrent_runs_with_conflict_error() {
    let seeder = Arc::new(MockTmdbSeeder::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(MockChangesClient {
        changed_ids: Vec::new(),
    });
    let trending_provider = Arc::new(TrendingProvider::new());
    let (engine, _temp) = create_test_engine();

    let (sync_service, _trigger_rx) = DailySyncService::new(
        seeder,
        catalog_store,
        detail_store,
        changes_provider,
        trending_provider,
        engine,
    );

    // Simulate an ongoing sync by manually setting is_syncing
    sync_service.is_syncing.store(true, Ordering::SeqCst);
    assert!(sync_service.is_syncing());

    let result = sync_service.run_sync_pipeline(false).await;
    match result {
        Err(EngineError::Conflict(msg)) => {
            assert!(msg.contains("already in progress"));
        }
        other => panic!("Expected Conflict error, got {other:?}"),
    }
}

#[tokio::test]
async fn daily_sync_executes_step_0_provider_sync_when_configured() {
    let seeder = Arc::new(MockTmdbSeeder::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(MockChangesClient {
        changed_ids: Vec::new(),
    });
    let trending_provider = Arc::new(TrendingProvider::new());
    let (engine, _temp) = create_test_engine();
    engine::traits::StorageEngine::initialize(&*engine)
        .await
        .unwrap();

    let config_store = Arc::new(engine::config::MockConfigStore::with_key("valid_api_key"));
    let metadata_provider = Arc::new(MockMetadataProvider {
        calls: std::sync::atomic::AtomicUsize::new(0),
    });

    let (sync_service, _trigger_rx) = DailySyncService::new(
        seeder,
        catalog_store,
        detail_store,
        changes_provider,
        trending_provider,
        engine.clone(),
    );
    let sync_service =
        sync_service.with_provider_sync(config_store, metadata_provider.clone(), engine);

    let outcome = sync_service.run_sync_pipeline(false).await.unwrap();
    assert_eq!(outcome, SyncOutcome::Success);
    assert_eq!(metadata_provider.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn daily_sync_executes_schedule_sync_when_configured() {
    let seeder = Arc::new(MockTmdbSeeder::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(MockChangesClient {
        changed_ids: Vec::new(),
    });
    let trending_provider = Arc::new(TrendingProvider::new());
    let (engine, _temp) = create_test_engine();
    engine::traits::StorageEngine::initialize(&*engine)
        .await
        .unwrap();

    let config_store = Arc::new(engine::config::MockConfigStore::with_key("valid_api_key"));
    let metadata_provider = Arc::new(MockMetadataProvider {
        calls: std::sync::atomic::AtomicUsize::new(0),
    });
    let schedule_provider = Arc::new(engine::tvmaze::MockScheduleProvider::with_items(vec![
        shared::models::ScheduleItem {
            id: "tvmaze_999".into(),
            show_title: "Daily Sync Show".into(),
            episode_title: "Pilot".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-12-25".into(),
            air_time: "21:00".into(),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            is_free_to_air: true,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: Some("BBC One".into()),
            show_id: None,
        },
    ]));

    let (sync_service, _trigger_rx) = DailySyncService::new(
        seeder,
        catalog_store,
        detail_store,
        changes_provider,
        trending_provider,
        engine.clone(),
    );
    let sync_service = sync_service
        .with_provider_sync(config_store, metadata_provider, engine.clone())
        .with_schedule_sync(schedule_provider, engine.clone());

    let outcome = sync_service.run_sync_pipeline(false).await.unwrap();
    assert_eq!(outcome, SyncOutcome::Success);

    let stored = engine::traits::ScheduleStore::get_filtered_schedule(&*engine)
        .await
        .unwrap();
    assert!(
        stored.iter().any(|item| item.id == "tvmaze_999"),
        "DailySyncService must persist TVMaze schedule items during sync"
    );
}

#[tokio::test]
async fn daily_sync_runner_with_initial_delay_defers_startup_and_handles_manual_or_shutdown() {
    let seeder = Arc::new(MockTmdbSeeder::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let changes_provider = Arc::new(MockChangesClient {
        changed_ids: Vec::new(),
    });
    let trending_provider = Arc::new(TrendingProvider::new());
    let (engine, _temp) = create_test_engine();

    let (sync_service, trigger_rx) = DailySyncService::new(
        seeder.clone(),
        catalog_store,
        detail_store,
        changes_provider,
        trending_provider,
        engine,
    );
    let sync_service = Arc::new(sync_service);

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handle = spawn_daily_sync_runner_with_initial_delay(
        sync_service.clone(),
        Duration::from_millis(80),
        Duration::from_millis(500),
        trigger_rx,
        shutdown_rx,
    );

    // Immediately after spawn, startup sync has not run yet
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(seeder.call_count(), 0);

    // Manual trigger during initial delay executes immediately
    let outcome = sync_service.trigger_manual_sync().await.unwrap();
    assert_eq!(outcome, SyncOutcome::Success);
    assert_eq!(seeder.call_count(), 1);
    assert!(seeder.last_force());

    // Shutdown cleanly
    let _ = shutdown_tx.send(true);
    assert!(tokio::time::timeout(Duration::from_millis(200), handle)
        .await
        .is_ok());

    // Shutdown during initial delay cancels deferred startup sync
    let seeder2 = Arc::new(MockTmdbSeeder::new());
    let (engine2, _temp2) = create_test_engine();
    let (sync_service2, trigger_rx2) = DailySyncService::new(
        seeder2.clone(),
        Arc::new(MockCatalogStore::new()),
        Arc::new(MockShowDetailStore::new()),
        Arc::new(MockChangesClient {
            changed_ids: Vec::new(),
        }),
        Arc::new(TrendingProvider::new()),
        engine2,
    );
    let (shutdown_tx2, shutdown_rx2) = tokio::sync::watch::channel(false);
    let handle2 = spawn_daily_sync_runner_with_initial_delay(
        Arc::new(sync_service2),
        Duration::from_millis(200),
        Duration::from_millis(500),
        trigger_rx2,
        shutdown_rx2,
    );
    tokio::time::sleep(Duration::from_millis(15)).await;
    let _ = shutdown_tx2.send(true);
    assert!(tokio::time::timeout(Duration::from_millis(200), handle2)
        .await
        .is_ok());
    assert_eq!(seeder2.call_count(), 0);
}
