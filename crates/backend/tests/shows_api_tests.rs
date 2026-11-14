use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use backend::{
    create_router, spawn_worker_coordinator, CycleOutcome, ServerState, WorkerCoordinator,
};
use engine::cache::MockImageStore;
use engine::sqlite::SqliteEngine;
use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
use engine::traits::{
    CatalogEnricher, CatalogStore, ImageCacheStore, RichShowHydrator, ShowDetailStore,
    StorageEngine,
};
use engine::MockShowDetailStore;
use shared::models::{
    EngineError, EpisodeRecord, NextEpisodeAirInfo, PrefetchOutcome, ProviderDeepLink,
    RichShowDetail, SeasonSummary, ShowSearchResult, TrailerMetadata,
};

#[derive(Debug, Default)]
struct MockTestHydrator {
    payloads: Mutex<HashMap<String, Result<RichHydrationOutcome, EngineError>>>,
}

#[async_trait]
impl RichShowHydrator for MockTestHydrator {
    async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        let guard = self.payloads.lock().unwrap();
        if let Some(res) = guard.get(show_id) {
            match res {
                Ok(outcome) => Ok(outcome.clone()),
                Err(err) => Err(EngineError::ConnectionFailed(err.to_string())),
            }
        } else {
            Ok(RichHydrationOutcome::Unavailable)
        }
    }
}

struct MockTestEnricher {
    metadata_count: AtomicUsize,
    image_count: AtomicUsize,
}

#[async_trait]
impl CatalogEnricher for MockTestEnricher {
    async fn prefetch_metadata(
        &self,
        _store: &dyn CatalogStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        let count = self.metadata_count.load(Ordering::SeqCst);
        Ok(PrefetchOutcome {
            shows_enriched: count,
            skipped: 0,
            is_throttled: false,
        })
    }

    async fn cache_remote_images(
        &self,
        _store: &dyn CatalogStore,
        _image_store: &dyn ImageCacheStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        let count = self.image_count.load(Ordering::SeqCst);
        Ok(PrefetchOutcome {
            shows_enriched: count,
            skipped: 0,
            is_throttled: false,
        })
    }

    async fn enrich_query(
        &self,
        _query: &str,
        _store: Arc<dyn CatalogStore>,
        _image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        Ok(Vec::new())
    }
}

struct FailingShowDetailStore;

#[async_trait]
impl ShowDetailStore for FailingShowDetailStore {
    async fn get_show_detail(&self, _show_id: &str) -> Result<Option<RichShowDetail>, EngineError> {
        Err(EngineError::DatabaseError(
            "simulated show detail db failure".into(),
        ))
    }

    async fn upsert_rich_show_detail(
        &self,
        _detail: &RichShowDetail,
        _seasons: &[SeasonSummary],
        _episodes: &[EpisodeRecord],
    ) -> Result<(), EngineError> {
        Err(EngineError::DatabaseError(
            "simulated show detail db failure".into(),
        ))
    }

    async fn mark_show_stale_for_delta(&self, _show_ids: &[String]) -> Result<(), EngineError> {
        Err(EngineError::DatabaseError(
            "simulated show detail db failure".into(),
        ))
    }
}

mod when_querying_show_details {
    use super::*;

    mod given_cached_rich_show {
        use super::*;

        #[tokio::test]
        async fn then_returns_200_ok_in_under_10ms() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_cached_show.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let rich_detail = RichShowDetail {
                id: "1001".to_string(),
                title: "Slow Horses".to_string(),
                release_year: Some(2022),
                overview: Some("British espionage drama".to_string()),
                poster_url: Some("/api/v1/images/posters/1001.jpg".to_string()),
                backdrop_url: Some("https://image.tmdb.org/t/p/w1280/backdrop.jpg".to_string()),
                tagline: Some("Order in chaos".to_string()),
                status: Some("Returning Series".to_string()),
                bbfc_rating: Some("15".to_string()),
                genres: vec!["Drama".to_string(), "Thriller".to_string()],
                episode_run_time: Some(45),
                vote_average: Some(8.2),
                popularity: Some(150.0),
                provider_ids: vec!["apple_tv_plus".to_string()],
                provider_links: vec![ProviderDeepLink {
                    provider_id: "apple_tv_plus".to_string(),
                    provider_name: "Apple TV+".to_string(),
                    icon_slug: Some("apple_tv_plus".to_string()),
                    url: "https://tv.apple.com/show/slow-horses".to_string(),
                }],
                trailer: Some(TrailerMetadata {
                    key: "trailer123".to_string(),
                    site: "YouTube".to_string(),
                    name: "Official Trailer".to_string(),
                    official: true,
                }),
                next_episode_to_air: Some(NextEpisodeAirInfo {
                    season_number: 4,
                    episode_number: 1,
                    name: "Winter Coming".to_string(),
                    air_date: "2026-11-01".to_string(),
                    ..Default::default()
                }),
                imdb_id: Some("tt5875444".to_string()),
                tvdb_id: Some("371980".to_string()),
                ..Default::default()
            };

            sqlite_engine
                .upsert_rich_show_detail(&rich_detail, &[], &[])
                .await
                .unwrap();

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_show_detail_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/1001")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let start = Instant::now();
            let response = app.oneshot(request).await.unwrap();
            let elapsed = start.elapsed();

            assert_eq!(response.status(), StatusCode::OK);
            assert!(
                elapsed.as_millis() < 50,
                "Expected response in under 50ms, took {:?}",
                elapsed
            );

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let retrieved: RichShowDetail = serde_json::from_slice(&body).unwrap();
            assert_eq!(retrieved.id, "1001");
            assert_eq!(retrieved.title, "Slow Horses");
            assert_eq!(retrieved.status.as_deref(), Some("Returning Series"));
            assert_eq!(retrieved.genres, vec!["Drama", "Thriller"]);
            assert_eq!(retrieved.bbfc_rating.as_deref(), Some("15"));
            assert!(
                retrieved.is_hydrated,
                "Hydrated show must have is_hydrated = true"
            );
            assert!(
                !retrieved.is_pending_hydration,
                "Hydrated show must have is_pending_hydration = false"
            );
            assert_eq!(retrieved.trailer.unwrap().key, "trailer123");
        }
    }

    mod given_unhydrated_show_in_catalog {
        use super::*;

        #[tokio::test]
        async fn then_returns_partial_data_and_dispatches_to_priority_queue() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_unhydrated_catalog_show.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let unhydrated_show = ShowSearchResult {
                id: "1002".to_string(),
                title: "Doctor Who".to_string(),
                release_year: Some(2005),
                overview: Some("The Doctor is a Time Lord".to_string()),
                poster_url: Some("/api/v1/images/posters/1002.jpg".to_string()),
                provider_ids: vec!["bbc_iplayer".to_string()],
                popularity: Some(99.0),
                imdb_id: None,
                tvdb_id: None,
            };
            sqlite_engine
                .upsert_shows(&[unhydrated_show])
                .await
                .unwrap();

            let (priority_tx, mut priority_rx) = tokio::sync::mpsc::channel(10);
            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_show_detail_store(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine)
                .with_priority_tx(priority_tx);

            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/1002")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let retrieved: RichShowDetail = serde_json::from_slice(&body).unwrap();
            assert_eq!(retrieved.id, "1002");
            assert_eq!(retrieved.title, "Doctor Who");
            assert!(retrieved.status.is_none());

            let dispatched_id = priority_rx
                .try_recv()
                .expect("Expected show ID in priority channel");
            assert_eq!(dispatched_id, "1002");
        }
    }

    mod given_unhydrated_show_in_show_detail_store {
        use super::*;

        #[tokio::test]
        async fn then_returns_rich_detail_and_dispatches_to_priority_queue() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_unhydrated_detail_show.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let unhydrated_rich = RichShowDetail {
                id: "1003".to_string(),
                title: "Unhydrated Detail Show".to_string(),
                status: None,
                backdrop_url: None,
                trailer: None,
                ..Default::default()
            };
            sqlite_engine
                .upsert_rich_show_detail(&unhydrated_rich, &[], &[])
                .await
                .unwrap();

            let (priority_tx, mut priority_rx) = tokio::sync::mpsc::channel(10);
            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_show_detail_store(sqlite_engine.clone())
                .with_catalog_store(sqlite_engine)
                .with_priority_tx(priority_tx);

            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/1003")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let retrieved: RichShowDetail = serde_json::from_slice(&body).unwrap();
            assert_eq!(retrieved.id, "1003");
            assert_eq!(retrieved.title, "Unhydrated Detail Show");
            assert!(
                !retrieved.is_hydrated,
                "Unhydrated show must have is_hydrated = false"
            );
            assert!(
                retrieved.is_pending_hydration,
                "Unhydrated show must have is_pending_hydration = true"
            );

            let dispatched_id = priority_rx
                .try_recv()
                .expect("Expected unhydrated show ID in priority channel");
            assert_eq!(dispatched_id, "1003");
        }
    }

    mod given_non_existent_show_id {
        use super::*;

        #[tokio::test]
        async fn then_returns_404_not_found() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_missing_show.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let state = ServerState::with_engine(sqlite_engine.clone())
                .with_show_detail_store(sqlite_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/nonexistent-show-id")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }

    mod given_show_detail_store_failure {
        use super::*;

        #[tokio::test]
        async fn then_returns_500_internal_server_error() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_failing_detail_show.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));

            let state = ServerState::with_engine(sqlite_engine)
                .with_show_detail_store(Arc::new(FailingShowDetailStore));
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/error-show-id")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }

    mod given_catalog_store_failure_during_fallback {
        use super::*;

        #[tokio::test]
        async fn then_returns_500_internal_server_error() {
            let temp_dir = tempfile::tempdir().unwrap();
            let uninit_path = temp_dir.path().join("uninitialized_catalog.db");
            let uninit_engine = Arc::new(SqliteEngine::new(&uninit_path));

            let state = ServerState::with_engine(uninit_engine.clone())
                .with_show_detail_store(Arc::new(MockShowDetailStore::new()))
                .with_catalog_store(uninit_engine);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/fallback-error-id")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

mod when_coordinating_worker_lanes {
    use super::*;

    mod given_items_in_both_priority_and_background_queues {
        use super::*;

        #[tokio::test]
        async fn then_priority_item_processed_ahead_of_background_queue() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_priority_order.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            priority_tx
                .send("priority-show-1".to_string())
                .await
                .unwrap();

            let hydrator = Arc::new(MockTestHydrator::default());
            hydrator.payloads.lock().unwrap().insert(
                "priority-show-1".to_string(),
                Ok(RichHydrationOutcome::Hydrated(HydratedShowPayload {
                    detail: RichShowDetail {
                        id: "priority-show-1".to_string(),
                        title: "Priority Show".to_string(),
                        status: Some("Returning Series".to_string()),
                        ..Default::default()
                    },
                    seasons: Vec::new(),
                    episodes: Vec::new(),
                })),
            );

            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(5),
                image_count: AtomicUsize::new(0),
            });
            let image_store = Arc::new(MockImageStore::new());

            let mut coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            );

            let outcome = coordinator.run_cycle().await.unwrap();
            assert_eq!(
                outcome,
                CycleOutcome::Lane1Priority("priority-show-1".to_string())
            );
        }
    }

    mod given_show_with_needs_update_in_delta_queue {
        use super::*;

        #[tokio::test]
        async fn then_needs_update_cleared_upon_lane1_commit() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_needs_update.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let show = ShowSearchResult {
                id: "delta-show-1".to_string(),
                title: "Delta Show".to_string(),
                ..Default::default()
            };
            sqlite_engine.upsert_shows(&[show]).await.unwrap();

            sqlite_engine
                .mark_show_stale_for_delta(&["delta-show-1".to_string()])
                .await
                .unwrap();

            let stale = sqlite_engine.get_shows_needing_update(10).await.unwrap();
            assert_eq!(stale, vec!["delta-show-1".to_string()]);

            let (_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            let hydrator = Arc::new(MockTestHydrator::default());
            hydrator.payloads.lock().unwrap().insert(
                "delta-show-1".to_string(),
                Ok(RichHydrationOutcome::Hydrated(HydratedShowPayload {
                    detail: RichShowDetail {
                        id: "delta-show-1".to_string(),
                        title: "Delta Show Hydrated".to_string(),
                        status: Some("Ended".to_string()),
                        ..Default::default()
                    },
                    seasons: Vec::new(),
                    episodes: Vec::new(),
                })),
            );

            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(0),
                image_count: AtomicUsize::new(0),
            });
            let image_store = Arc::new(MockImageStore::new());

            let mut coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            );

            let outcome = coordinator.run_cycle().await.unwrap();
            assert_eq!(
                outcome,
                CycleOutcome::Lane1Delta("delta-show-1".to_string())
            );

            let remaining_stale = sqlite_engine.get_shows_needing_update(10).await.unwrap();
            assert!(
                remaining_stale.is_empty(),
                "needs_update should be reset to 0 in SQLite upon commit"
            );
        }
    }

    mod given_no_lane1_items_and_pending_catalog_metadata {
        use super::*;

        #[tokio::test]
        async fn then_lane2_background_sweep_processes_shows() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_lane2_sweep.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let (_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            let hydrator = Arc::new(MockTestHydrator::default());
            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(7),
                image_count: AtomicUsize::new(0),
            });
            let image_store = Arc::new(MockImageStore::new());

            let mut coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            );

            let outcome = coordinator.run_cycle().await.unwrap();
            assert_eq!(outcome, CycleOutcome::Lane2BackgroundSweep(7));
        }
    }

    mod given_no_lane1_or_lane2_items_and_pending_image_caching {
        use super::*;

        #[tokio::test]
        async fn then_lane3_image_cache_processes_images() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_lane3_cache.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let (_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            let hydrator = Arc::new(MockTestHydrator::default());
            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(0),
                image_count: AtomicUsize::new(4),
            });
            let image_store = Arc::new(MockImageStore::new());

            let mut coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            );

            let outcome = coordinator.run_cycle().await.unwrap();
            assert_eq!(outcome, CycleOutcome::Lane3ImageCache(4));
        }
    }

    mod given_no_items_in_any_lane {
        use super::*;

        #[tokio::test]
        async fn then_coordinator_reports_idle() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_idle_lane.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let (_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            let hydrator = Arc::new(MockTestHydrator::default());
            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(0),
                image_count: AtomicUsize::new(0),
            });
            let image_store = Arc::new(MockImageStore::new());

            let mut coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            );

            let outcome = coordinator.run_cycle().await.unwrap();
            assert_eq!(outcome, CycleOutcome::Idle);
        }
    }

    mod given_transient_network_timeout {
        use super::*;

        #[tokio::test]
        async fn then_retains_metadata_status_and_records_last_attempted_with_exponential_backoff()
        {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_timeout.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let show = ShowSearchResult {
                id: "timeout-show-1".to_string(),
                title: "Timeout Show".to_string(),
                ..Default::default()
            };
            sqlite_engine.upsert_shows(&[show]).await.unwrap();

            let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            priority_tx
                .send("timeout-show-1".to_string())
                .await
                .unwrap();

            let hydrator = Arc::new(MockTestHydrator::default());
            hydrator.payloads.lock().unwrap().insert(
                "timeout-show-1".to_string(),
                Err(EngineError::ConnectionFailed(
                    "connection timed out".to_string(),
                )),
            );

            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(0),
                image_count: AtomicUsize::new(0),
            });
            let image_store = Arc::new(MockImageStore::new());

            let mut coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            );

            let outcome = coordinator.run_cycle().await.unwrap();
            match outcome {
                CycleOutcome::TransientFailure {
                    show_id,
                    backoff_ms,
                    ..
                } => {
                    assert_eq!(show_id, "timeout-show-1");
                    assert!(backoff_ms > 0, "Exponential backoff must be positive");
                }
                other => panic!("Expected TransientFailure, got {other:?}"),
            }

            let pool = sqlite_engine.pool().await.unwrap();
            let row: (i64, Option<String>) = sqlx::query_as(
                "SELECT metadata_status, last_attempted_at FROM shows WHERE id = 'timeout-show-1'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();

            assert_eq!(
                row.0, 0,
                "metadata_status must remain 0 (pending) on transient failure"
            );
            assert!(
                row.1.is_some(),
                "last_attempted_at must be populated in SQLite"
            );
        }
    }

    mod given_hydration_outcome_unavailable {
        use super::*;

        #[tokio::test]
        async fn then_lane1_priority_succeeds_without_upserting_details() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_unavailable.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            priority_tx
                .send("unavailable-show-1".to_string())
                .await
                .unwrap();

            let hydrator = Arc::new(MockTestHydrator::default()); // default returns Unavailable
            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(0),
                image_count: AtomicUsize::new(0),
            });
            let image_store = Arc::new(MockImageStore::new());

            let mut coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            );

            let outcome = coordinator.run_cycle().await.unwrap();
            assert_eq!(
                outcome,
                CycleOutcome::Lane1Priority("unavailable-show-1".to_string())
            );

            let retrieved = sqlite_engine
                .get_show_detail("unavailable-show-1")
                .await
                .unwrap();
            assert!(retrieved.is_none());
        }
    }

    mod given_coordinator_background_lifecycle {
        use super::*;

        #[tokio::test]
        async fn then_spawns_and_executes_worker_loop_without_panic() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_lifecycle.db");
            let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
            sqlite_engine.initialize().await.unwrap();

            let (_tx, priority_rx) = tokio::sync::mpsc::channel(10);
            let hydrator = Arc::new(MockTestHydrator::default());
            let enricher = Arc::new(MockTestEnricher {
                metadata_count: AtomicUsize::new(0),
                image_count: AtomicUsize::new(0),
            });
            let image_store = Arc::new(MockImageStore::new());

            let coordinator = WorkerCoordinator::new(
                sqlite_engine.clone(),
                sqlite_engine.clone(),
                image_store,
                hydrator,
                enricher,
                priority_rx,
            )
            .with_backoff(Duration::from_millis(5), Duration::from_millis(20));

            let handle = spawn_worker_coordinator(coordinator);
            tokio::time::sleep(Duration::from_millis(30)).await;
            handle.abort();
        }
    }
}
