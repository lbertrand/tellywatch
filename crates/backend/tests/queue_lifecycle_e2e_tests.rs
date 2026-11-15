use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use backend::{
    create_router, spawn_worker_coordinator, CycleOutcome, ServerState, WorkerCoordinator,
};
use backend::worker::delta::{sweep_delta_changes_full, sweep_delta_changes_with_queue};
use engine::cache::MockImageStore;
use engine::sqlite::SqliteEngine;
use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
use engine::traits::{
    CatalogEnricher, CatalogStore, ImageCacheStore, QueueStore, RichShowHydrator, ShowDetailStore,
    StorageEngine, TmdbChangesProvider, WatchlistStore,
};
use shared::models::{
    EngineError, EpisodeRecord, PrefetchOutcome, RichShowDetail, SeasonSummary, ShowSearchResult,
};

// --- Mock Hydrator ---
#[derive(Debug, Default)]
struct MockTmdbHydrator {
    payloads: Mutex<HashMap<String, Result<RichHydrationOutcome, EngineError>>>,
    fetch_counts: Mutex<HashMap<String, usize>>,
}

impl MockTmdbHydrator {
    fn with_show(self, id: &str, outcome: RichHydrationOutcome) -> Self {
        self.payloads
            .lock()
            .unwrap()
            .insert(id.to_string(), Ok(outcome));
        self
    }
}

#[async_trait]
impl RichShowHydrator for MockTmdbHydrator {
    async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        let mut count_guard = self.fetch_counts.lock().unwrap();
        *count_guard.entry(show_id.to_string()).or_insert(0) += 1;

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

// --- Mock Changes Provider ---
struct MockChangesProvider {
    changed_ids: Vec<String>,
}

#[async_trait]
impl TmdbChangesProvider for MockChangesProvider {
    async fn fetch_changed_show_ids(
        &self,
        _start_date: &str,
        _end_date: &str,
    ) -> Result<Vec<String>, EngineError> {
        Ok(self.changed_ids.clone())
    }
}

// --- No-Op Enricher ---
struct NoopEnricher;

#[async_trait]
impl CatalogEnricher for NoopEnricher {
    async fn prefetch_metadata(
        &self,
        _store: &dyn CatalogStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        Ok(PrefetchOutcome::default())
    }

    async fn cache_remote_images(
        &self,
        _store: &dyn CatalogStore,
        _image_store: &dyn ImageCacheStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        Ok(PrefetchOutcome::default())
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

// ==============================================================================
// TEST 1: Daily Catalog Refresh Triggers Jobs and Worker Hydrates SQLite DB
// ==============================================================================
#[tokio::test]
async fn test_daily_refresh_triggers_queue_and_worker_hydrates_sqlite_db() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("daily_refresh_e2e.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // 1. GIVEN mock TMDB configured with rich metadata for show "daily-show-1"
    let hydrator = Arc::new(MockTmdbHydrator::default().with_show(
        "daily-show-1",
        RichHydrationOutcome::Hydrated(HydratedShowPayload {
            detail: RichShowDetail {
                id: "daily-show-1".to_string(),
                title: "Daily Ingested Series".to_string(),
                overview: Some("Rich overview from TMDB".to_string()),
                status: Some("Returning Series".to_string()),
                popularity: Some(88.0),
                vote_average: Some(8.5),
                ..Default::default()
            },
            seasons: vec![SeasonSummary {
                season_number: 1,
                episode_count: 2,
                name: "Season 1".to_string(),
                ..Default::default()
            }],
            episodes: vec![
                EpisodeRecord {
                    show_id: "daily-show-1".to_string(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Episode 1".to_string(),
                    overview: Some("Pilot overview".to_string()),
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "daily-show-1".to_string(),
                    season_number: 1,
                    episode_number: 2,
                    name: "Episode 2".to_string(),
                    overview: Some("Followup overview".to_string()),
                    ..Default::default()
                },
            ],
        }),
    ));

    // 2. WHEN new shows are inserted into SQLite shows table (simulating daily seeder ingest)
    let new_show = ShowSearchResult {
        id: "daily-show-1".to_string(),
        title: "Daily Ingested Series".to_string(),
        popularity: Some(88.0),
        poster_url: Some("/api/v1/images/posters/daily-show-1.jpg".to_string()),
        ..Default::default()
    };
    engine.upsert_shows(&[new_show]).await.unwrap();

    // THEN automated trigger trg_shows_insert_tmdb_job MUST have created a job at priority 1
    let pending_jobs: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tmdb_jobs WHERE show_id = 'daily-show-1' AND status = 0")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pending_jobs.0, 1, "Shows insert trigger must enqueue job into tmdb_jobs");

    let job_row: (i32, f64, String) = sqlx::query_as("SELECT priority, popularity, job_type FROM tmdb_jobs WHERE show_id = 'daily-show-1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(job_row.0, 1, "Catalog seeder jobs default to priority 1");
    assert_eq!(job_row.1, 88.0, "Popularity must match show popularity");
    assert_eq!(job_row.2, "show");

    // 3. WHEN WorkerCoordinator runs to process the queue
    let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
    let coordinator = WorkerCoordinator::new(
        engine.clone(),
        engine.clone(),
        Arc::new(MockImageStore::new()),
        hydrator.clone(),
        Arc::new(NoopEnricher),
        priority_rx,
    )
    .with_queue_store(engine.clone());

    let handle = spawn_worker_coordinator(coordinator.clone());

    // Await coordinator to process the job
    let mut done = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tmdb_jobs WHERE show_id = 'daily-show-1' AND job_type = 'show'")
            .fetch_one(&pool)
            .await
            .unwrap();
        if count.0 == 0 {
            done = true;
            break;
        }
    }
    coordinator.shutdown();
    let _ = handle.await;

    assert!(done, "tmdb_jobs row must be removed upon successful hydration");

    // 4. VERIFY SQLite database contains rich details, seasons, and episodes
    let detail = engine.get_show_detail("daily-show-1").await.unwrap().expect("show_details should exist");
    assert_eq!(detail.title, "Daily Ingested Series");
    assert_eq!(detail.status.as_deref(), Some("Returning Series"));
    assert_eq!(detail.vote_average, Some(8.5));
    assert!(detail.is_hydrated, "Detail must be marked is_hydrated = true");

    let seasons = engine.get_show_seasons("daily-show-1").await.unwrap();
    assert_eq!(seasons.len(), 1);
    assert_eq!(seasons[0].season_number, 1);
    assert_eq!(seasons[0].episodes.len(), 2);
    assert_eq!(seasons[0].episodes[0].name, "Episode 1");
    assert_eq!(seasons[0].episodes[1].name, "Episode 2");
}

// ==============================================================================
// TEST 2: Delta Sweeper Queues Modified Shows at Priority 10 and Updates SQLite
// ==============================================================================
#[tokio::test]
async fn test_delta_sweeper_queues_modified_shows_at_priority_10_and_updates_db() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("delta_sweep_e2e.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // 1. Insert existing show into SQLite shows table
    let existing_show = ShowSearchResult {
        id: "delta-show-42".to_string(),
        title: "Original Series Title".to_string(),
        popularity: Some(95.0),
        ..Default::default()
    };
    engine.upsert_shows(&[existing_show]).await.unwrap();

    // Clear initial trigger job to test pure delta sweeper execution
    sqlx::query("DELETE FROM tmdb_jobs").execute(&pool).await.unwrap();

    // 2. Mock TMDB Changes provider returns delta-show-42 as changed in the last 24h
    let changes_provider = Arc::new(MockChangesProvider {
        changed_ids: vec!["delta-show-42".to_string()],
    });

    let hydrator = Arc::new(MockTmdbHydrator::default().with_show(
        "delta-show-42",
        RichHydrationOutcome::Hydrated(HydratedShowPayload {
            detail: RichShowDetail {
                id: "delta-show-42".to_string(),
                title: "Updated Series Title (Season Finale)".to_string(),
                status: Some("Ended".to_string()),
                popularity: Some(95.0),
                ..Default::default()
            },
            seasons: vec![SeasonSummary {
                season_number: 1,
                episode_count: 10,
                name: "Season 1".to_string(),
                ..Default::default()
            }],
            episodes: vec![EpisodeRecord {
                show_id: "delta-show-42".to_string(),
                season_number: 1,
                episode_number: 10,
                name: "Series Finale".to_string(),
                ..Default::default()
            }],
        }),
    ));

    // 3. Execute delta sweeper with queue store
    let swept_ids = sweep_delta_changes_with_queue(
        &*engine,
        &*changes_provider,
        Some(&*engine),
    )
    .await
    .unwrap();

    assert_eq!(swept_ids, vec!["delta-show-42".to_string()]);

    // Verify tmdb_jobs received priority = 10 delta job
    let delta_job: (i32, String) = sqlx::query_as("SELECT priority, job_type FROM tmdb_jobs WHERE show_id = 'delta-show-42'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(delta_job.0, 10, "Delta jobs MUST be enqueued at priority 10");
    assert_eq!(delta_job.1, "show");

    // 4. Run WorkerCoordinator to process delta job
    let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
    let mut coordinator = WorkerCoordinator::new(
        engine.clone(),
        engine.clone(),
        Arc::new(MockImageStore::new()),
        hydrator,
        Arc::new(NoopEnricher),
        priority_rx,
    )
    .with_queue_store(engine.clone());

    let cycle_outcome = coordinator.run_cycle().await.unwrap();
    assert!(
        matches!(cycle_outcome, CycleOutcome::Lane1Delta(ref id) if id == "delta-show-42"),
        "Coordinator must process delta-show-42 in Lane 1, got {:?}",
        cycle_outcome
    );

    // Verify job is removed from tmdb_jobs
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tmdb_jobs WHERE show_id = 'delta-show-42' AND job_type = 'show'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.0, 0, "Job must be deleted from queue on completion");

    // Verify SQLite details updated
    let detail = engine.get_show_detail("delta-show-42").await.unwrap().unwrap();
    assert_eq!(detail.title, "Updated Series Title (Season Finale)");
    assert_eq!(detail.status.as_deref(), Some("Ended"));
}

// ==============================================================================
// TEST 3: User Click in UI Escalates to Priority 100 and Immediately Updates SQLite
// ==============================================================================
#[tokio::test]
async fn test_user_click_escalates_to_priority_100_and_updates_db() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("user_click_e2e.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // 1. Insert unhydrated show into shows
    let show = ShowSearchResult {
        id: "clicked-show-77".to_string(),
        title: "Clicked Series".to_string(),
        popularity: Some(50.0),
        ..Default::default()
    };
    engine.upsert_shows(&[show]).await.unwrap();
    sqlx::query("DELETE FROM tmdb_jobs").execute(&pool).await.unwrap();

    // 2. Mock TMDB Hydrator with rich payload
    let hydrator = Arc::new(MockTmdbHydrator::default().with_show(
        "clicked-show-77",
        RichHydrationOutcome::Hydrated(HydratedShowPayload {
            detail: RichShowDetail {
                id: "clicked-show-77".to_string(),
                title: "Clicked Series (Fully Hydrated)".to_string(),
                tagline: Some("A gripping user journey".to_string()),
                status: Some("In Production".to_string()),
                popularity: Some(50.0),
                ..Default::default()
            },
            seasons: vec![SeasonSummary {
                season_number: 1,
                episode_count: 5,
                name: "Season 1".to_string(),
                ..Default::default()
            }],
            episodes: Vec::new(),
        }),
    ));

    // 3. Set up Axum Router with ServerState
    let (tx, priority_rx) = tokio::sync::mpsc::channel(100);
    let state = ServerState::with_engine(engine.clone())
        .with_show_detail_store(engine.clone())
        .with_catalog_store(engine.clone())
        .with_queue_store(engine.clone())
        .with_priority_tx(tx);

    let app = create_router(state);

    // 4. Simulate user clicking on show in UI: GET /api/v1/shows/clicked-show-77
    let req = Request::builder()
        .uri("/api/v1/shows/clicked-show-77")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Read initial response: is_pending_hydration = true, is_hydrated = false
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let initial_resp: RichShowDetail = serde_json::from_slice(&body_bytes).unwrap();
    assert!(!initial_resp.is_hydrated);
    assert!(initial_resp.is_pending_hydration);

    // Verify tmdb_jobs received priority = 100 job
    let click_job: (i32, String) = sqlx::query_as("SELECT priority, job_type FROM tmdb_jobs WHERE show_id = 'clicked-show-77'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(click_job.0, 100, "User click MUST escalate priority to 100");
    assert_eq!(click_job.1, "sync_show");

    // 5. Run WorkerCoordinator to process priority 100 job
    let mut coordinator = WorkerCoordinator::new(
        engine.clone(),
        engine.clone(),
        Arc::new(MockImageStore::new()),
        hydrator,
        Arc::new(NoopEnricher),
        priority_rx,
    )
    .with_queue_store(engine.clone());

    let cycle_outcome = coordinator.run_cycle().await.unwrap();
    assert!(
        matches!(cycle_outcome, CycleOutcome::Lane1Priority(ref id) if id == "clicked-show-77"),
        "Coordinator must process priority 100 user click, got {:?}",
        cycle_outcome
    );

    // Verify job completed and deleted
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tmdb_jobs WHERE show_id = 'clicked-show-77' AND job_type = 'sync_show'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.0, 0, "Job must be deleted from queue upon completion");

    // 6. Verify SQLite show_details is now hydrated
    let detail = engine.get_show_detail("clicked-show-77").await.unwrap().unwrap();
    assert!(detail.is_hydrated, "Show must be hydrated in SQLite");
    assert_eq!(detail.title, "Clicked Series (Fully Hydrated)");
    assert_eq!(detail.tagline.as_deref(), Some("A gripping user journey"));
}

// ==============================================================================
// TEST 4: Priority Ordering: User Click (100) > Delta Update (10) > Seeder (1)
// ==============================================================================
#[tokio::test]
async fn test_strict_queue_priority_ordering() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("priority_hierarchy_e2e.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    // Push 3 jobs with different priorities
    // Job A: Priority 1 (Background Seeder, highest popularity 500)
    engine.push_tmdb_job("show", "show-seeder", -1, 1, 500.0).await.unwrap();
    // Job B: Priority 10 (Delta Sweeper, moderate popularity 100)
    engine.push_tmdb_job("show", "show-delta", -1, 10, 100.0).await.unwrap();
    // Job C: Priority 100 (User Click, lowest popularity 1.0)
    engine.push_tmdb_job("sync_show", "show-user-click", -1, 100, 1.0).await.unwrap();

    // Claim jobs one by one and assert order
    // 1st claim: MUST be User Click (priority 100)
    let claim1 = engine.claim_tmdb_jobs(1, 60).await.unwrap();
    assert_eq!(claim1.len(), 1);
    assert_eq!(claim1[0].show_id, "show-user-click");
    assert_eq!(claim1[0].priority, 100);

    // 2nd claim: MUST be Delta Update (priority 10)
    let claim2 = engine.claim_tmdb_jobs(1, 60).await.unwrap();
    assert_eq!(claim2.len(), 1);
    assert_eq!(claim2[0].show_id, "show-delta");
    assert_eq!(claim2[0].priority, 10);

    // 3rd claim: MUST be Background Seeder (priority 1)
    let claim3 = engine.claim_tmdb_jobs(1, 60).await.unwrap();
    assert_eq!(claim3.len(), 1);
    assert_eq!(claim3[0].show_id, "show-seeder");
    assert_eq!(claim3[0].priority, 1);
}

// ==============================================================================
// TEST 5: Terminal 404 / Unavailable Show Completes Queue and Prevents Infinite Loops
// ==============================================================================
#[tokio::test]
async fn test_terminal_unavailable_show_completes_queue_without_infinite_loops() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("terminal_404_e2e.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let _pool = engine.pool().await.unwrap();

    // Insert show into shows table
    let show = ShowSearchResult {
        id: "ghost-show-404".to_string(),
        title: "Ghost Show 404".to_string(),
        popularity: Some(10.0),
        ..Default::default()
    };
    engine.upsert_shows(&[show]).await.unwrap();

    // Mock TMDB hydrator returns Unavailable
    let hydrator = Arc::new(MockTmdbHydrator::default().with_show(
        "ghost-show-404",
        RichHydrationOutcome::Unavailable,
    ));

    // Verify 1 pending job from insert trigger
    let pending_before = engine.get_queue_stats().await.unwrap().tmdb_pending;
    assert_eq!(pending_before, 1);

    // Run coordinator
    let (_priority_tx, priority_rx) = tokio::sync::mpsc::channel(10);
    let mut coordinator = WorkerCoordinator::new(
        engine.clone(),
        engine.clone(),
        Arc::new(MockImageStore::new()),
        hydrator.clone(),
        Arc::new(NoopEnricher),
        priority_rx,
    )
    .with_queue_store(engine.clone());

    let outcome = coordinator.run_cycle().await.unwrap();
    assert!(
        matches!(outcome, CycleOutcome::Lane1Delta(ref id) if id == "ghost-show-404"),
        "Coordinator must process ghost-show-404, got {:?}",
        outcome
    );

    // Verify job was deleted from queue
    let pending_after = engine.get_queue_stats().await.unwrap().tmdb_pending;
    assert_eq!(pending_after, 0, "Queue must reach 0 pending when show is unavailable");

    // Verify TMDB fetch was called exactly once and not re-queried
    let fetch_counts = hydrator.fetch_counts.lock().unwrap();
    assert_eq!(fetch_counts.get("ghost-show-404"), Some(&1));

    // Verify next coordinator cycle is Idle (no looping)
    let next_outcome = coordinator.run_cycle().await.unwrap();
    assert_eq!(next_outcome, CycleOutcome::Idle);
}

// ==============================================================================
// TEST 6: Delta Sweep with Gap > 14 Days Enqueues Watchlist Shows for Catch-up
// ==============================================================================
#[tokio::test]
async fn test_delta_sweep_gap_exceeded_enqueues_watchlist_shows() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("gap_catchup_e2e.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // 1. Insert a show in shows & add to watchlist
    let show = ShowSearchResult {
        id: "watchlist-tracked-1".to_string(),
        title: "Tracked Series".to_string(),
        popularity: Some(80.0),
        ..Default::default()
    };
    engine.upsert_shows(&[show]).await.unwrap();
    engine.add_to_watchlist("watchlist-tracked-1").await.unwrap();

    // Clear initial insert trigger job
    sqlx::query("DELETE FROM tmdb_jobs").execute(&pool).await.unwrap();

    // 2. Set last_delta_sweep_at to 25 days ago (gap exceeded > 14 days)
    let past_timestamp = "2026-10-20T00:00:00Z";
    engine.set_last_delta_sweep_at(past_timestamp).await.unwrap();

    // Mock Changes Provider returns nothing new in the clamped 14-day window
    let changes_provider = Arc::new(MockChangesProvider {
        changed_ids: vec![],
    });

    // 3. Execute sweep_delta_changes_full with watchlist_store
    let swept = sweep_delta_changes_full(
        &*engine,
        &*changes_provider,
        Some(&*engine),
        Some(&*engine),
    )
    .await
    .unwrap();
    assert!(swept.is_empty(), "TMDB changes feed returned 0 items");

    // 4. Verify watchlist-tracked-1 was automatically enqueued at priority 10 due to gap > 14 days
    let queued: Vec<(String, i32)> = sqlx::query_as(
        "SELECT show_id, priority FROM tmdb_jobs WHERE show_id = 'watchlist-tracked-1'"
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(queued.len(), 1, "Watchlist show must be enqueued when gap exceeds 14 days");
    assert_eq!(queued[0].0, "watchlist-tracked-1");
    assert_eq!(queued[0].1, 10, "Watchlist catch-up job must be at priority 10");

    // 5. Verify last_delta_sweep_at was updated to modern timestamp
    let updated_ts = engine.get_last_delta_sweep_at().await.unwrap().unwrap();
    assert_ne!(updated_ts, past_timestamp);
}

// ==============================================================================
// TEST 7: Viewing Already-Hydrated Stale Show Enqueues Background Refresh (Priority 100)
// ==============================================================================
#[tokio::test]
async fn test_viewing_hydrated_stale_show_enqueues_background_refresh() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("hydrated_stale_e2e.db");
    let engine = Arc::new(SqliteEngine::new(&db_path));
    engine.initialize().await.unwrap();

    let pool = engine.pool().await.unwrap();

    // 1. Insert show and rich details with updated_at = 48 hours ago
    let show = ShowSearchResult {
        id: "stale-show-88".to_string(),
        title: "Stale Series".to_string(),
        popularity: Some(60.0),
        ..Default::default()
    };
    engine.upsert_shows(&[show]).await.unwrap();

    sqlx::query(
        "INSERT INTO show_details (show_id, tagline, status, updated_at) VALUES ('stale-show-88', 'Existing Tagline', 'Returning Series', datetime('now', '-48 hours'))"
    )
    .execute(&pool)
    .await
    .unwrap();

    // Clear initial trigger job
    sqlx::query("DELETE FROM tmdb_jobs").execute(&pool).await.unwrap();

    // 2. Set up Axum router
    let (tx, mut priority_rx) = tokio::sync::mpsc::channel(10);
    let state = ServerState::with_engine(engine.clone())
        .with_show_detail_store(engine.clone())
        .with_catalog_store(engine.clone())
        .with_queue_store(engine.clone())
        .with_priority_tx(tx);

    let app = create_router(state);

    // 3. User views show detail: GET /api/v1/shows/stale-show-88
    let req = Request::builder()
        .uri("/api/v1/shows/stale-show-88")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Verify response: is_hydrated = true, is_pending_hydration = false (instant render, NO polling)
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let detail: RichShowDetail = serde_json::from_slice(&body_bytes).unwrap();
    assert!(detail.is_hydrated, "Show must report is_hydrated = true for instant UI rendering");
    assert!(!detail.is_pending_hydration, "Hydrated show must NOT cause the UI to poll");
    assert_eq!(detail.tagline.as_deref(), Some("Existing Tagline"));

    // 4. Verify priority 100 refresh job was enqueued in SQLite tmdb_jobs in background
    let queued: (i32, String) = sqlx::query_as(
        "SELECT priority, job_type FROM tmdb_jobs WHERE show_id = 'stale-show-88'"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(queued.0, 100, "Background refresh must be queued at priority 100");
    assert_eq!(queued.1, "sync_show");

    // Verify priority_tx also received the notification
    assert_eq!(priority_rx.try_recv().ok(), Some("stale-show-88".to_string()));
}
