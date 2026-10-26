use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use engine::cache::MockImageStore;
use engine::mock::{MockCatalogStore, MockShowDetailStore};
use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
use engine::traits::{CatalogEnricher, CatalogStore, ImageCacheStore, RichShowHydrator};
use shared::models::{EngineError, PrefetchOutcome, RichShowDetail};

use super::*;

struct MockHydrator {
    outcome: Result<RichHydrationOutcome, EngineError>,
}

#[async_trait]
impl RichShowHydrator for MockHydrator {
    async fn fetch_unified_show_detail(
        &self,
        _show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        match &self.outcome {
            Ok(RichHydrationOutcome::Hydrated(p)) => Ok(RichHydrationOutcome::Hydrated(p.clone())),
            Ok(RichHydrationOutcome::Unavailable) => Ok(RichHydrationOutcome::Unavailable),
            Err(e) => Err(EngineError::ConnectionFailed(e.to_string())),
        }
    }
}

struct MockEnricher {
    meta_outcome: Result<PrefetchOutcome, EngineError>,
    image_outcome: Result<PrefetchOutcome, EngineError>,
}

#[async_trait]
impl CatalogEnricher for MockEnricher {
    async fn prefetch_metadata(
        &self,
        _store: &dyn CatalogStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        self.meta_outcome.clone()
    }

    async fn cache_remote_images(
        &self,
        _store: &dyn CatalogStore,
        _image_store: &dyn ImageCacheStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        self.image_outcome.clone()
    }

    async fn enrich_query(
        &self,
        _query: &str,
        _store: Arc<dyn CatalogStore>,
        _image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        Ok(Vec::new())
    }
}

fn sample_payload() -> HydratedShowPayload {
    HydratedShowPayload {
        detail: RichShowDetail {
            id: "show-1".to_string(),
            title: "Test Show".to_string(),
            ..Default::default()
        },
        seasons: vec![],
        episodes: vec![],
    }
}

#[tokio::test]
async fn test_run_cycle_priority_channel() {
    let detail_store = Arc::new(MockShowDetailStore::new());
    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(MockHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(sample_payload())),
    });
    let enricher = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Ok(PrefetchOutcome::default()),
    });
    let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(5);
    priority_tx.send("priority-show".to_string()).await.unwrap();

    let mut coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        priority_rx,
    );

    let outcome = coordinator.run_cycle().await.unwrap();
    assert_eq!(
        outcome,
        CycleOutcome::Lane1Priority("priority-show".to_string())
    );
    assert_eq!(coordinator.telemetry().episodes.processed_count(), 1);
}

#[tokio::test]
async fn test_run_cycle_delta_rehydration() {
    let detail_store = Arc::new(MockShowDetailStore::new());
    detail_store
        .mark_show_stale_for_delta(&["delta-show".to_string()])
        .await
        .unwrap();

    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(MockHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(sample_payload())),
    });
    let enricher = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Ok(PrefetchOutcome::default()),
    });
    let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(5);

    let mut coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        priority_rx,
    );

    let outcome = coordinator.run_cycle().await.unwrap();
    assert_eq!(outcome, CycleOutcome::Lane1Delta("delta-show".to_string()));
}

#[tokio::test]
async fn test_run_cycle_lane1_transient_failure() {
    let detail_store = Arc::new(MockShowDetailStore::new());
    detail_store
        .mark_show_stale_for_delta(&["failing-show".to_string()])
        .await
        .unwrap();

    let catalog_store = Arc::new(MockCatalogStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(MockHydrator {
        outcome: Err(EngineError::ConnectionFailed("TMDB timeout".to_string())),
    });
    let enricher = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Ok(PrefetchOutcome::default()),
    });
    let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(5);

    let mut coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        priority_rx,
    );

    let outcome = coordinator.run_cycle().await.unwrap();
    match outcome {
        CycleOutcome::TransientFailure { show_id, .. } => {
            assert_eq!(show_id, "failing-show");
        }
        other => panic!("Expected TransientFailure, got {other:?}"),
    }
}

#[tokio::test]
async fn test_run_cycle_lane2_catalog_missing_metadata_success_and_unavailable() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "cat-1".to_string(),
            title: "Catalog Show 1".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();

    let detail_store = Arc::new(MockShowDetailStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(MockHydrator {
        outcome: Ok(RichHydrationOutcome::Hydrated(sample_payload())),
    });
    let enricher = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Ok(PrefetchOutcome::default()),
    });
    let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(5);

    let mut coordinator = WorkerCoordinator::new(
        detail_store.clone(),
        catalog_store.clone(),
        image_store.clone(),
        hydrator,
        enricher.clone(),
        priority_rx,
    );

    let outcome = coordinator.run_cycle().await.unwrap();
    assert_eq!(outcome, CycleOutcome::Lane2BackgroundSweep(1));
    assert_eq!(coordinator.telemetry().metadata.processed_count(), 1);

    // Unavailable show test (returns Ok(None))
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "cat-unavail".to_string(),
            title: "Unavailable Show".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();
    let unavail_hydrator = Arc::new(MockHydrator {
        outcome: Ok(RichHydrationOutcome::Unavailable),
    });
    let (_tx2, rx2) = tokio::sync::mpsc::channel(5);
    let mut coordinator2 = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        unavail_hydrator,
        enricher,
        rx2,
    );
    let outcome2 = coordinator2.run_cycle().await.unwrap();
    assert_eq!(outcome2, CycleOutcome::Idle);
}

#[tokio::test]
async fn test_run_cycle_lane2_catalog_missing_metadata_errors() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    catalog_store
        .upsert_shows(&[shared::models::ShowSearchResult {
            id: "cat-err".to_string(),
            title: "Error Show".to_string(),
            overview: None,
            poster_url: None,
            ..Default::default()
        }])
        .await
        .unwrap();

    let detail_store = Arc::new(MockShowDetailStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let enricher = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Ok(PrefetchOutcome::default()),
    });

    // 1. 401 Unauthorized
    let hydrator_401 = Arc::new(MockHydrator {
        outcome: Err(EngineError::ConnectionFailed(
            "HTTP 401: Unauthorized".to_string(),
        )),
    });
    let (_tx1, rx1) = tokio::sync::mpsc::channel(5);
    let mut coord1 = WorkerCoordinator::new(
        detail_store.clone(),
        catalog_store.clone(),
        image_store.clone(),
        hydrator_401,
        enricher.clone(),
        rx1,
    );
    let res1 = coord1.run_cycle().await;
    assert!(res1.is_err());
    assert_eq!(coord1.telemetry().metadata.error_count(), 1);

    // 2. 429 Throttled
    let hydrator_429 = Arc::new(MockHydrator {
        outcome: Err(EngineError::ConnectionFailed(
            "429 Too Many Requests Throttled".to_string(),
        )),
    });
    let (_tx2, rx2) = tokio::sync::mpsc::channel(5);
    let mut coord2 = WorkerCoordinator::new(
        detail_store.clone(),
        catalog_store.clone(),
        image_store.clone(),
        hydrator_429,
        enricher.clone(),
        rx2,
    );
    let res2 = coord2.run_cycle().await;
    assert!(res2.is_err());
    assert!(coord2.telemetry().metadata.is_throttled());

    // 3. Generic Error
    let hydrator_generic = Arc::new(MockHydrator {
        outcome: Err(EngineError::DatabaseError("database timeout".to_string())),
    });
    let (_tx3, rx3) = tokio::sync::mpsc::channel(5);
    let mut coord3 = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator_generic,
        enricher,
        rx3,
    );
    let res3 = coord3.run_cycle().await;
    assert!(res3.is_err());
}

#[tokio::test]
async fn test_run_cycle_fallback_prefetch_and_image_cache_branches() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(MockHydrator {
        outcome: Ok(RichHydrationOutcome::Unavailable),
    });

    // 1. Fallback prefetch throttled
    let enricher_throttled = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome {
            shows_enriched: 0,
            skipped: 0,
            is_throttled: true,
        }),
        image_outcome: Ok(PrefetchOutcome::default()),
    });
    let (_tx1, rx1) = tokio::sync::mpsc::channel(5);
    let mut coord1 = WorkerCoordinator::new(
        detail_store.clone(),
        catalog_store.clone(),
        image_store.clone(),
        hydrator.clone(),
        enricher_throttled,
        rx1,
    );
    let _ = coord1.run_cycle().await;
    assert!(coord1.telemetry().metadata.is_throttled());

    // 2. Fallback prefetch error
    let enricher_meta_err = Arc::new(MockEnricher {
        meta_outcome: Err(EngineError::DatabaseError("meta fail".to_string())),
        image_outcome: Ok(PrefetchOutcome::default()),
    });
    let (_tx2, rx2) = tokio::sync::mpsc::channel(5);
    let mut coord2 = WorkerCoordinator::new(
        detail_store.clone(),
        catalog_store.clone(),
        image_store.clone(),
        hydrator.clone(),
        enricher_meta_err,
        rx2,
    );
    let res2 = coord2.run_cycle().await;
    assert!(res2.is_err());
    assert_eq!(coord2.telemetry().metadata.error_count(), 1);

    // 3. Fallback image cache throttled
    let enricher_img_throttled = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Ok(PrefetchOutcome {
            shows_enriched: 0,
            skipped: 0,
            is_throttled: true,
        }),
    });
    let (_tx3, rx3) = tokio::sync::mpsc::channel(5);
    let mut coord3 = WorkerCoordinator::new(
        detail_store.clone(),
        catalog_store.clone(),
        image_store.clone(),
        hydrator.clone(),
        enricher_img_throttled,
        rx3,
    );
    let _ = coord3.run_cycle().await;
    assert!(coord3.telemetry().images.is_throttled());

    // 4. Fallback image cache error
    let enricher_img_err = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Err(EngineError::DatabaseError("img fail".to_string())),
    });
    let (_tx4, rx4) = tokio::sync::mpsc::channel(5);
    let mut coord4 = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher_img_err,
        rx4,
    );
    let res4 = coord4.run_cycle().await;
    assert!(res4.is_err());
    assert_eq!(coord4.telemetry().images.error_count(), 1);
}

#[tokio::test]
async fn test_coordinator_shutdown_receiver_and_spawn_function() {
    let catalog_store = Arc::new(MockCatalogStore::new());
    let detail_store = Arc::new(MockShowDetailStore::new());
    let image_store = Arc::new(MockImageStore::new());
    let hydrator = Arc::new(MockHydrator {
        outcome: Ok(RichHydrationOutcome::Unavailable),
    });
    let enricher = Arc::new(MockEnricher {
        meta_outcome: Ok(PrefetchOutcome::default()),
        image_outcome: Ok(PrefetchOutcome::default()),
    });
    let (_tx, rx) = tokio::sync::mpsc::channel(5);

    let coordinator = WorkerCoordinator::new(
        detail_store,
        catalog_store,
        image_store,
        hydrator,
        enricher,
        rx,
    );

    let shutdown_rx = coordinator.shutdown_receiver();
    assert!(!*shutdown_rx.borrow());

    let handle = spawn_worker_coordinator(coordinator.clone());
    coordinator.shutdown();
    assert!(*shutdown_rx.borrow());

    let res = tokio::time::timeout(Duration::from_millis(500), handle).await;
    assert!(
        res.is_ok(),
        "Spawned coordinator should exit cleanly on shutdown"
    );
}
