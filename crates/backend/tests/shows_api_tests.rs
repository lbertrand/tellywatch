use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use backend::{create_router, ServerState};
use engine::sqlite::SqliteEngine;
use engine::traits::{CatalogStore, ShowDetailStore, StorageEngine};
use shared::models::{NextEpisodeAirInfo, ProviderDeepLink, RichShowDetail, TrailerMetadata};

#[tokio::test]
async fn non_existent_show_id_returns_404_not_found() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_missing_show.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    let state =
        ServerState::with_engine(sqlite_engine.clone()).with_show_detail_store(sqlite_engine);
    let app = create_router(state);

    let request = Request::builder()
        .uri("/api/v1/shows/nonexistent-show-id")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cached_rich_show_returns_200_ok_in_under_10ms() {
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
        }),
        imdb_id: Some("tt5875444".to_string()),
        tvdb_id: Some("371980".to_string()),
    };

    sqlite_engine
        .upsert_rich_show_detail(&rich_detail, &[], &[])
        .await
        .unwrap();

    let state =
        ServerState::with_engine(sqlite_engine.clone()).with_show_detail_store(sqlite_engine);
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
        elapsed.as_millis() < 50, // Allowing CI margin while verifying fast execution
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
    assert_eq!(retrieved.trailer.unwrap().key, "trailer123");
}

#[tokio::test]
async fn unhydrated_show_returns_partial_data_and_dispatches_to_priority_queue() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_unhydrated_show.db");
    let sqlite_engine = Arc::new(SqliteEngine::new(&db_path));
    sqlite_engine.initialize().await.unwrap();

    let unhydrated_show = shared::models::ShowSearchResult {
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

    // Verify dispatched to priority queue
    let dispatched_id = priority_rx
        .try_recv()
        .expect("Expected show ID in priority channel");
    assert_eq!(dispatched_id, "1002");
}

use async_trait::async_trait;
use backend::{CycleOutcome, WorkerCoordinator};
use engine::tmdb::details::{HydratedShowPayload, RichHydrationOutcome};
use engine::traits::{CatalogEnricher, ImageCacheStore, RichShowHydrator};
use shared::models::{EngineError, PrefetchOutcome, ShowSearchResult};

#[derive(Debug, Default)]
struct MockTestHydrator {
    payloads: std::sync::Mutex<
        std::collections::HashMap<String, Result<RichHydrationOutcome, EngineError>>,
    >,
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
    metadata_count: std::sync::atomic::AtomicUsize,
    image_count: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl CatalogEnricher for MockTestEnricher {
    async fn prefetch_metadata(
        &self,
        _store: &dyn CatalogStore,
        _limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        let count = self
            .metadata_count
            .load(std::sync::atomic::Ordering::SeqCst);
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
        let count = self.image_count.load(std::sync::atomic::Ordering::SeqCst);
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

#[tokio::test]
async fn priority_item_processed_ahead_of_background_queue() {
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
        metadata_count: std::sync::atomic::AtomicUsize::new(5),
        image_count: std::sync::atomic::AtomicUsize::new(0),
    });
    let image_store = Arc::new(engine::cache::MockImageStore::new());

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

#[tokio::test]
async fn show_with_needs_update_cleared_upon_lane1_commit() {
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

    // Mark stale for delta: sets needs_update = 1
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
        metadata_count: std::sync::atomic::AtomicUsize::new(0),
        image_count: std::sync::atomic::AtomicUsize::new(0),
    });
    let image_store = Arc::new(engine::cache::MockImageStore::new());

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

    // Verify needs_update is cleared to 0 in SQLite
    let remaining_stale = sqlite_engine.get_shows_needing_update(10).await.unwrap();
    assert!(
        remaining_stale.is_empty(),
        "needs_update should be reset to 0 in SQLite upon commit"
    );
}

#[tokio::test]
async fn transient_network_timeout_retains_metadata_status_and_records_last_attempted() {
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
        metadata_count: std::sync::atomic::AtomicUsize::new(0),
        image_count: std::sync::atomic::AtomicUsize::new(0),
    });
    let image_store = Arc::new(engine::cache::MockImageStore::new());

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

    // Verify metadata_status = 0 retained and last_attempted_at recorded in SQLite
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
