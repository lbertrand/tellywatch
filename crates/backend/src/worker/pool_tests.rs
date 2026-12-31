use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use engine::mock::{MockCatalogStore, MockShowDetailStore};
use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
use engine::traits::{QueueStore, RichShowHydrator, ShowDetailStore};
use shared::models::{EpisodeRecord, RichShowDetail, SeasonSummary};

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
async fn test_run_summary_logger_ticks_and_shuts_down() {
    let telemetry = Arc::new(CoordinatorTelemetry::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let logger_handle = tokio::spawn(run_summary_logger(
        catalog_store,
        None,
        telemetry.clone(),
        Duration::from_millis(10),
        Arc::new(tokio::sync::RwLock::new(())),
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
        .push_tmdb_job("show", "show-1", -1, 100, 50.0)
        .await
        .unwrap();

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    telemetry.catalog.record_processed(5);

    let logger_handle = tokio::spawn(run_summary_logger(
        catalog_store,
        Some(queue_store.clone()),
        telemetry.clone(),
        Duration::from_millis(10),
        Arc::new(tokio::sync::RwLock::new(())),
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

#[test]
fn format_summary_extras_reports_only_interval_errors_and_throttling() {
    assert_eq!(format_summary_extras(0, 0, false), "");
    assert_eq!(format_summary_extras(0, 3, false), "");
    assert_eq!(format_summary_extras(1, 1, false), " • +1 error (1 total)");
    assert_eq!(format_summary_extras(2, 5, false), " • +2 errors (5 total)");
    assert_eq!(format_summary_extras(0, 2, true), " • throttled");
    assert_eq!(
        format_summary_extras(2, 5, true),
        " • +2 errors (5 total), throttled"
    );
}
