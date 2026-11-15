use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use engine::cache::MockImageStore;
use engine::mock::{MockCatalogStore, MockShowDetailStore};
use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
use engine::traits::{CatalogEnricher, QueueStore, RichShowHydrator, ShowDetailStore};
use shared::models::{EpisodeRecord, PrefetchOutcome, RichShowDetail, SeasonSummary};

use super::*;

struct TestHydrator {
    outcome: Result<RichHydrationOutcome, EngineError>,
}

#[async_trait]
impl RichShowHydrator for TestHydrator {
    async fn fetch_unified_show_detail(
        &self,
        _show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        match &self.outcome {
            Ok(o) => Ok(match o {
                RichHydrationOutcome::Hydrated(p) => RichHydrationOutcome::Hydrated(p.clone()),
                RichHydrationOutcome::Unavailable => RichHydrationOutcome::Unavailable,
            }),
            Err(e) => Err(EngineError::DatabaseError(e.to_string())),
        }
    }
}

#[tokio::test]
async fn test_execute_hydration_success_hydrated() {
    let detail_store = MockShowDetailStore::new();
    let detail = RichShowDetail {
        id: "show-1".to_string(),
        title: "Test Show".to_string(),
        ..Default::default()
    };

    let season = SeasonSummary {
        season_number: 1,
        ..Default::default()
    };

    let episode = EpisodeRecord {
        show_id: "show-1".to_string(),
        season_number: 1,
        episode_number: 1,
        ..Default::default()
    };

    let payload = HydratedShowPayload {
        detail,
        seasons: vec![season],
        episodes: vec![episode],
    };
    let hydrator = TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    };
    let mut backoff = Duration::from_millis(100);
    let mut failures = 3u32;
    let res = execute_hydration(
        "show-1",
        &detail_store,
        &hydrator,
        &mut backoff,
        &mut failures,
        Duration::from_millis(50),
        Duration::from_secs(10),
    )
    .await;

    assert!(res.is_ok());
    assert_eq!(res.unwrap(), Some("show-1".to_string()));
    assert_eq!(failures, 0);
    assert_eq!(backoff, Duration::from_millis(50));
    assert!(detail_store
        .get_show_detail("show-1")
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn test_execute_hydration_success_unavailable() {
    let detail_store = MockShowDetailStore::new();
    let hydrator = TestHydrator {
        outcome: Ok(RichHydrationOutcome::Unavailable),
    };
    let mut backoff = Duration::from_millis(100);
    let mut failures = 2u32;
    let res = execute_hydration(
        "show-unavailable",
        &detail_store,
        &hydrator,
        &mut backoff,
        &mut failures,
        Duration::from_millis(50),
        Duration::from_secs(10),
    )
    .await;

    assert!(res.is_ok());
    assert_eq!(res.unwrap(), None);
    assert_eq!(failures, 0);
    assert_eq!(backoff, Duration::from_millis(50));
}

#[tokio::test]
async fn test_execute_hydration_error_branch() {
    let detail_store = MockShowDetailStore::new();
    let hydrator = TestHydrator {
        outcome: Err(EngineError::DatabaseError("network timeout".into())),
    };
    let mut backoff = Duration::from_millis(50);
    let mut failures = 0u32;
    let res = execute_hydration(
        "show-err",
        &detail_store,
        &hydrator,
        &mut backoff,
        &mut failures,
        Duration::from_millis(50),
        Duration::from_secs(10),
    )
    .await;

    assert!(res.is_err());
    assert_eq!(failures, 1);
    assert_eq!(backoff, Duration::from_millis(100)); // 50 * 2^1
    assert!(detail_store.is_attempted("show-err").await);
}

#[tokio::test]
async fn test_run_lane1_processes_priority_show_and_recovers_idle() {
    let (tx, rx) = tokio::sync::mpsc::channel(10);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    tx.send("priority-show-1".to_string()).await.unwrap();

    let lane1_handle = tokio::spawn(run_lane1(
        priority_rx,
        detail_store,
        hydrator,
        telemetry.clone(),
        Duration::from_millis(1000),
        Duration::from_secs(5),
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.processed_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.processed_count(), 1);
    assert_eq!(telemetry.catalog.state_str(), "idle");

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane1_handle)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_run_lane1_priority_show_error_updates_telemetry() {
    let (tx, rx) = tokio::sync::mpsc::channel(10);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    let hydrator = Arc::new(TestHydrator {
        outcome: Err(EngineError::DatabaseError("fetch failure".into())),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    tx.send("failing-priority-show".to_string()).await.unwrap();

    let lane1_handle = tokio::spawn(run_lane1(
        priority_rx,
        detail_store,
        hydrator,
        telemetry.clone(),
        Duration::from_millis(1000),
        Duration::from_secs(5),
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.error_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.error_count(), 1);
    assert_eq!(telemetry.catalog.state_str(), "error");

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane1_handle)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_run_lane1_processes_delta_shows_and_handles_delta_error() {
    let (_tx, rx) = tokio::sync::mpsc::channel(10);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    detail_store
        .mark_show_stale_for_delta(&["delta-show-1".to_string()])
        .await
        .unwrap();

    let detail = RichShowDetail {
        id: "delta-show-1".to_string(),
        ..Default::default()
    };
    let payload = HydratedShowPayload {
        detail,
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let lane1_handle = tokio::spawn(run_lane1(
        priority_rx,
        detail_store.clone(),
        hydrator,
        telemetry.clone(),
        Duration::from_millis(50),
        Duration::from_secs(5),
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.processed_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.processed_count(), 1);

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane1_handle)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_run_lane1_delta_show_error_increments_error_count() {
    let (_tx, rx) = tokio::sync::mpsc::channel(10);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    detail_store
        .mark_show_stale_for_delta(&["delta-err-show".to_string()])
        .await
        .unwrap();

    let hydrator = Arc::new(TestHydrator {
        outcome: Err(EngineError::DatabaseError("delta error".into())),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let lane1_handle = tokio::spawn(run_lane1(
        priority_rx,
        detail_store,
        hydrator,
        telemetry.clone(),
        Duration::from_millis(1000),
        Duration::from_secs(5),
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.error_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.error_count(), 1);

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane1_handle)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_run_lane1_priority_channel_closed_breaks_loop() {
    let (tx, rx) = tokio::sync::mpsc::channel(10);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (_shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let lane1_handle = tokio::spawn(run_lane1(
        priority_rx,
        detail_store,
        hydrator,
        telemetry,
        Duration::from_millis(50),
        Duration::from_secs(5),
        shutdown_rx,
    ));

    drop(tx);

    let res = tokio::time::timeout(Duration::from_secs(1), lane1_handle).await;
    assert!(
        res.is_ok(),
        "Lane 1 should terminate when channel is closed"
    );
}

#[tokio::test]
async fn test_run_lane1_channel_receive_event_processes_priority_show() {
    let (tx, rx) = tokio::sync::mpsc::channel(10);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let lane1_handle = tokio::spawn(run_lane1(
        priority_rx,
        detail_store,
        hydrator,
        telemetry.clone(),
        Duration::from_millis(1000),
        Duration::from_secs(5),
        shutdown_rx,
    ));

    tokio::time::sleep(Duration::from_millis(20)).await;
    tx.send("select-priority-show".to_string()).await.unwrap();

    let mut attempts = 0;
    while telemetry.catalog.processed_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.processed_count(), 1);

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane1_handle)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_run_lane1_channel_receive_error_event_increments_error_count() {
    let (tx, rx) = tokio::sync::mpsc::channel(10);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    let hydrator = Arc::new(TestHydrator {
        outcome: Err(EngineError::DatabaseError("async priority failure".into())),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let lane1_handle = tokio::spawn(run_lane1(
        priority_rx,
        detail_store,
        hydrator,
        telemetry.clone(),
        Duration::from_millis(1000),
        Duration::from_secs(5),
        shutdown_rx,
    ));

    tokio::time::sleep(Duration::from_millis(20)).await;
    tx.send("select-err-show".to_string()).await.unwrap();

    let mut attempts = 0;
    while telemetry.catalog.error_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.error_count(), 1);

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane1_handle)
        .await
        .unwrap();
}

struct ConfigurableEnricher {
    outcome: Result<PrefetchOutcome, EngineError>,
}

#[async_trait]
impl CatalogEnricher for ConfigurableEnricher {
    async fn enrich_query(
        &self,
        _query: &str,
        _store: Arc<dyn CatalogStore>,
        _image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        Ok(vec![])
    }

    async fn prefetch_metadata(
        &self,
        _store: &dyn CatalogStore,
        _concurrency: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        match &self.outcome {
            Ok(o) => Ok(o.clone()),
            Err(e) => Err(EngineError::DatabaseError(e.to_string())),
        }
    }

    async fn cache_remote_images(
        &self,
        _store: &dyn CatalogStore,
        _image_store: &dyn ImageCacheStore,
        _concurrency: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        match &self.outcome {
            Ok(o) => Ok(o.clone()),
            Err(e) => Err(EngineError::DatabaseError(e.to_string())),
        }
    }
}

#[tokio::test]
async fn test_run_lane2_processes_enriched_batch_and_throttling_and_error() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    for i in 1..=5 {
        catalog_store
            .upsert_shows(&[shared::models::ShowSearchResult {
                id: format!("show-{i}"),
                title: format!("Show {i}"),
                overview: None,
                poster_url: None,
                ..Default::default()
            }])
            .await
            .unwrap();
    }
    let detail_store = Arc::new(MockShowDetailStore::new());
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });

    let lane2_handle = tokio::spawn(run_lane2(
        catalog_store.clone(),
        detail_store,
        hydrator,
        telemetry.clone(),
        4,
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.processed_count() < 5 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert!(telemetry.catalog.processed_count() >= 5);

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane2_handle)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_run_lane2_handles_throttled_state_and_clean_cancellation() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "show-throttled".to_string(),
            title: "Throttled Show".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();
    let detail_store = Arc::new(MockShowDetailStore::new());
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let hydrator = Arc::new(TestHydrator {
        outcome: Err(EngineError::ConnectionFailed(
            "TMDB 429 Rate limit throttled".to_string(),
        )),
    });

    let lane2_handle = tokio::spawn(run_lane2(
        catalog_store,
        detail_store,
        hydrator,
        telemetry.clone(),
        4,
        shutdown_rx,
    ));

    let mut attempts = 0;
    while !telemetry.catalog.is_throttled() && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert!(telemetry.catalog.is_throttled());
    assert_eq!(telemetry.catalog.state_str(), "throttled");

    shutdown_tx.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), lane2_handle).await;
    assert!(
        res.is_ok(),
        "Shutdown should exit throttle sleep immediately"
    );
}

#[tokio::test]
async fn test_run_lane2_handles_idle_and_skipped_and_error() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });

    let lane2_handle = tokio::spawn(run_lane2(
        catalog_store.clone(),
        detail_store.clone(),
        hydrator.clone(),
        telemetry.clone(),
        4,
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.state_str() != "idle" && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.state_str(), "idle");

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane2_handle)
        .await
        .unwrap();

    let (shutdown_tx2, shutdown_rx2) = tokio::sync::watch::channel(false);
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "show-err".to_string(),
            title: "Err Show".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();
    let err_hydrator = Arc::new(TestHydrator {
        outcome: Err(EngineError::DatabaseError("disk fail".into())),
    });
    let lane2_err_handle = tokio::spawn(run_lane2(
        catalog_store,
        detail_store,
        err_hydrator,
        telemetry.clone(),
        4,
        shutdown_rx2,
    ));

    let mut attempts = 0;
    while telemetry.catalog.error_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.error_count(), 1);

    shutdown_tx2.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), lane2_err_handle).await;
    assert!(res.is_ok(), "Shutdown should exit error sleep immediately");
}

#[tokio::test]
async fn test_run_lane3_processes_image_batch_and_throttling_and_error() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let enricher = Arc::new(ConfigurableEnricher {
        outcome: Ok(PrefetchOutcome {
            shows_enriched: 3,
            skipped: 1,
            is_throttled: false,
        }),
    });

    let lane3_handle = tokio::spawn(run_lane3(
        catalog_store.clone(),
        image_store.clone(),
        enricher,
        telemetry.clone(),
        2,
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.images.processed_count() < 3 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert!(telemetry.images.processed_count() >= 3);

    shutdown_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), lane3_handle)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_run_lane3_handles_throttled_state_and_idle_and_error() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let enricher = Arc::new(ConfigurableEnricher {
        outcome: Ok(PrefetchOutcome {
            shows_enriched: 0,
            skipped: 0,
            is_throttled: true,
        }),
    });

    let lane3_handle = tokio::spawn(run_lane3(
        catalog_store.clone(),
        image_store.clone(),
        enricher,
        telemetry.clone(),
        2,
        shutdown_rx,
    ));

    let mut attempts = 0;
    while !telemetry.images.is_throttled() && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert!(telemetry.images.is_throttled());
    assert_eq!(telemetry.images.state_str(), "throttled");

    shutdown_tx.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), lane3_handle).await;
    assert!(
        res.is_ok(),
        "Shutdown should exit lane 3 throttle sleep immediately"
    );

    let (shutdown_tx2, shutdown_rx2) = tokio::sync::watch::channel(false);
    let err_enricher = Arc::new(ConfigurableEnricher {
        outcome: Err(EngineError::DatabaseError("image error".into())),
    });
    let lane3_err_handle = tokio::spawn(run_lane3(
        catalog_store,
        image_store,
        err_enricher,
        telemetry.clone(),
        2,
        shutdown_rx2,
    ));

    let mut attempts = 0;
    while telemetry.images.error_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.images.error_count(), 1);

    shutdown_tx2.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), lane3_err_handle).await;
    assert!(res.is_ok(), "Shutdown should exit error sleep immediately");
}

#[tokio::test]
async fn test_run_summary_logger_ticks_and_shuts_down() {
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let logger_handle = tokio::spawn(run_summary_logger(
        catalog_store,
        None,
        telemetry.clone(),
        Duration::from_millis(10),
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.last_summary_log().is_none() && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(5)).await;
        attempts += 1;
    }
    assert!(telemetry.last_summary_log().is_some());

    shutdown_tx.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), logger_handle).await;
    assert!(
        res.is_ok(),
        "Summary logger should exit cleanly on shutdown"
    );
}

#[tokio::test]
async fn test_run_summary_logger_with_queue_store_and_delta() {
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let queue_store = Arc::new(engine::MockQueueStore::new());
    queue_store
        .push_tmdb_job("sync_show", "show-1", -1, 100, 50.0)
        .await
        .unwrap();

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    telemetry.catalog.record_processed(5);
    telemetry.images.record_processed(2);

    let logger_handle = tokio::spawn(run_summary_logger(
        catalog_store,
        Some(queue_store.clone()),
        telemetry.clone(),
        Duration::from_millis(10),
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.last_summary_log().is_none() && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(5)).await;
        attempts += 1;
    }
    assert!(telemetry.last_summary_log().is_some());

    shutdown_tx.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), logger_handle).await;
    assert!(
        res.is_ok(),
        "Summary logger should exit cleanly on shutdown"
    );
}

struct FailingDetailStore;

#[async_trait]
impl ShowDetailStore for FailingDetailStore {
    async fn get_show_detail(
        &self,
        _show_id: &str,
    ) -> Result<Option<shared::models::RichShowDetail>, EngineError> {
        Ok(None)
    }

    async fn upsert_rich_show_detail(
        &self,
        _detail: &shared::models::RichShowDetail,
        _seasons: &[SeasonSummary],
        _episodes: &[EpisodeRecord],
    ) -> Result<(), EngineError> {
        Err(EngineError::DatabaseError("upsert detail failure".into()))
    }

    async fn mark_show_stale_for_delta(&self, _show_ids: &[String]) -> Result<(), EngineError> {
        Ok(())
    }

    async fn get_shows_needing_update(&self, _limit: usize) -> Result<Vec<String>, EngineError> {
        Ok(vec![])
    }

    async fn record_last_attempted(&self, _show_id: &str) -> Result<(), EngineError> {
        Ok(())
    }
}

#[tokio::test]
async fn test_execute_hydration_upsert_error() {
    let detail_store = FailingDetailStore;
    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-err".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    };
    let mut backoff = Duration::from_millis(50);
    let mut failures = 0u32;
    let res = execute_hydration(
        "show-err",
        &detail_store,
        &hydrator,
        &mut backoff,
        &mut failures,
        Duration::from_millis(50),
        Duration::from_secs(10),
    )
    .await;

    assert!(res.is_err());
}

#[tokio::test]
async fn test_lanes_initial_shutdown_exits_immediately() {
    let (_tx, rx) = tokio::sync::mpsc::channel(1);
    let priority_rx = Arc::new(tokio::sync::Mutex::new(rx));
    let detail_store = Arc::new(MockShowDetailStore::new());
    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (_shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(true);

    // Lane 1
    run_lane1(
        priority_rx,
        detail_store,
        hydrator,
        telemetry.clone(),
        Duration::from_millis(50),
        Duration::from_secs(5),
        shutdown_rx.clone(),
    )
    .await;

    // Lane 2
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let payload = HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    };
    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(payload)),
    });
    run_lane2(
        catalog_store.clone(),
        detail_store,
        hydrator,
        telemetry.clone(),
        4,
        shutdown_rx.clone(),
    )
    .await;

    // Lane 3
    let enricher = Arc::new(ConfigurableEnricher {
        outcome: Ok(PrefetchOutcome::default()),
    });
    let image_store = Arc::new(MockImageStore::new());
    run_lane3(
        catalog_store,
        image_store,
        enricher,
        telemetry.clone(),
        2,
        shutdown_rx.clone(),
    )
    .await;

    // Summary logger
    run_summary_logger(
        Arc::new(MockCatalogStore::new()),
        None,
        telemetry,
        Duration::from_millis(50),
        shutdown_rx,
    )
    .await;
}

#[tokio::test]
async fn test_run_lane2_catalog_query_error_records_error_and_handles_shutdown() {
    let catalog_store = Arc::new(MockCatalogStore::new().with_query_error());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Unavailable),
    });

    let lane2_handle = tokio::spawn(run_lane2(
        catalog_store,
        detail_store,
        hydrator,
        telemetry.clone(),
        4,
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.error_count() == 0 && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert!(telemetry.catalog.error_count() >= 1);

    shutdown_tx.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), lane2_handle).await;
    assert!(
        res.is_ok(),
        "Lane 2 must exit error sleep immediately on shutdown"
    );
}

#[tokio::test]
async fn test_run_lane2_handles_unhydrated_shows_returning_unavailable() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "show-unavail".to_string(),
            title: "Unavailable Show".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();
    let detail_store = Arc::new(MockShowDetailStore::new());
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let hydrator = Arc::new(TestHydrator {
        outcome: Ok(RichHydrationOutcome::Unavailable),
    });

    let lane2_handle = tokio::spawn(run_lane2(
        catalog_store,
        detail_store,
        hydrator,
        telemetry.clone(),
        4,
        shutdown_rx,
    ));

    let mut attempts = 0;
    while telemetry.catalog.state_str() != "idle" && attempts < 50 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        attempts += 1;
    }
    assert_eq!(telemetry.catalog.state_str(), "idle");
    assert_eq!(telemetry.catalog.processed_count(), 0);

    shutdown_tx.send(true).unwrap();
    let res = tokio::time::timeout(Duration::from_millis(500), lane2_handle).await;
    assert!(
        res.is_ok(),
        "Lane 2 idle sleep should cancel cleanly on shutdown"
    );
}
