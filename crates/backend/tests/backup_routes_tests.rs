use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use backend::{
    create_router, spawn_worker_coordinator, CloudBackupCoordinator, ServerState, WorkerCoordinator,
};
use engine::shell::MockMetadataProvider;
use engine::{
    CatalogStore, ConfigStore, MockCloudDriveProvider, MockConfigStore, MockScheduleProvider,
    MockTmdbValidator, ShowDetailStore, SqliteEngine, StorageEngine, WatchlistStore,
};
use http_body_util::BodyExt;
use shared::models::{
    CloudBackupStatusResponse, CloudBackupSyncState, DatabaseRestoreSummary, EpisodeRecord,
    GoogleAuthUrlResponse, RichShowDetail, SeasonSummary, ShowSearchResult,
    SubscriptionUpdateRequest, DRIVE_DB_SNAPSHOT_FILE_NAME, DRIVE_USER_BACKUP_FILE_NAME,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use tower::ServiceExt;

async fn read_body_json<T: serde::de::DeserializeOwned>(resp: axum::response::Response) -> T {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).expect("valid JSON response")
}

async fn setup_real_sqlite_app(
    debounce: Duration,
) -> (
    TempDir,
    Arc<SqliteEngine>,
    Arc<MockCloudDriveProvider>,
    Arc<MockConfigStore>,
    Arc<CloudBackupCoordinator>,
    Arc<WorkerCoordinator>,
    ServerState,
    tokio::sync::watch::Sender<bool>,
) {
    let dir = TempDir::new().unwrap();
    let engine = Arc::new(SqliteEngine::new(dir.path().join("app.db")));
    engine.initialize().await.unwrap();

    let drive = Arc::new(MockCloudDriveProvider::new());
    let config = Arc::new(MockConfigStore::with_key("dummy_tmdb_key"));

    let (priority_tx, priority_rx) = tokio::sync::mpsc::channel(64);
    let tmdb_validator = Arc::new(MockTmdbValidator::new(true));
    let worker_coord = Arc::new(
        WorkerCoordinator::new(
            engine.clone(),
            engine.clone(),
            Arc::new(engine::TmdbClient::new()),
            priority_rx,
        )
        .with_queue_store(engine.clone())
        .with_delta_sweeper_enabled(false),
    );

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let backup_coord = Arc::new(
        CloudBackupCoordinator::new(engine.clone(), drive.clone(), config.clone())
            .with_worker_coordinator(worker_coord.clone())
            .with_debounce_duration(debounce),
    );
    backup_coord.spawn_debounce_worker(shutdown_rx.clone());

    let state = ServerState::new(
        engine.clone(),
        engine.clone(),
        engine.clone(),
        config.clone(),
        tmdb_validator,
        Arc::new(MockScheduleProvider::new()),
        Arc::new(MockMetadataProvider::new()),
    )
    .with_catalog_store(engine.clone())
    .with_watchlist_store(engine.clone())
    .with_show_detail_store(engine.clone())
    .with_dashboard_store(engine.clone())
    .with_queue_store(engine.clone())
    .with_priority_tx(priority_tx)
    .with_coordinator(worker_coord.clone())
    .with_backup_coordinator(backup_coord.clone())
    .with_bound_port(9191);

    (
        dir,
        engine,
        drive,
        config,
        backup_coord,
        worker_coord,
        state,
        shutdown_tx,
    )
}

async fn connect_via_oauth_routes(app: &axum::Router) -> String {
    let cfg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::to_string(&serde_json::json!({
                        "client_id": "test-client-id",
                        "client_secret": "test-client-secret",
                        "auto_sync_enabled": true,
                        "daily_db_snapshot_enabled": true
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cfg_resp.status(), StatusCode::OK);
    let cfg_status: CloudBackupStatusResponse = read_body_json(cfg_resp).await;
    assert!(matches!(
        cfg_status.state,
        CloudBackupSyncState::Disconnected | CloudBackupSyncState::Error
    ));
    assert!(cfg_status.config.has_client_secret);

    // Ensure secret omitted in update preserves existing client_secret
    let update_toggle_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"client_id":"test-client-id","client_secret":"","auto_sync_enabled":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let updated_status: CloudBackupStatusResponse = read_body_json(update_toggle_resp).await;
    assert!(updated_status.config.has_client_secret);

    let url_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/backup/google/auth-url")
                .header(header::HOST, "127.0.0.1:4321")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(url_resp.status(), StatusCode::OK);
    let auth_data: GoogleAuthUrlResponse = read_body_json(url_resp).await;
    assert!(auth_data.auth_url.contains("4321"));

    // Invalid CSRF state must fail with 400 Bad Request
    let bad_cb = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/backup/google/callback?code=ok_code&state=wrong_state")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_cb.status(), StatusCode::BAD_REQUEST);

    // Valid CSRF state connects cleanly and returns redirect HTML
    let good_cb = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/backup/google/callback?code=ok_code&state={}",
                    auth_data.state
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(good_cb.status(), StatusCode::OK);
    let body = String::from_utf8_lossy(&good_cb.into_body().collect().await.unwrap().to_bytes())
        .to_string();
    assert!(body.contains("/#settings"));
    auth_data.state
}

#[tokio::test]
async fn rapid_mutations_coalesce_debounce_and_drive_failure_does_not_block_ui() {
    let (_dir, engine, drive, _cfg, _backup_coord, _wc, state, shutdown_tx) =
        setup_real_sqlite_app(Duration::from_millis(80)).await;

    engine
        .upsert_shows(&[ShowSearchResult {
            id: "s1".to_string(),
            title: "Test Show".to_string(),
            release_year: Some(2024),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(50.0),
            imdb_id: None,
            tvdb_id: None,
        }])
        .await
        .unwrap();
    engine
        .upsert_rich_show_detail(
            &RichShowDetail {
                id: "s1".to_string(),
                title: "Test Show".to_string(),
                status: Some("Returning Series".to_string()),
                is_hydrated: true,
                ..Default::default()
            },
            &[SeasonSummary {
                season_number: 1,
                episode_count: 2,
                name: "Season 1".to_string(),
                poster_url: None,
                overview: None,
            }],
            &[
                EpisodeRecord {
                    show_id: "s1".to_string(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Ep 1".to_string(),
                    air_date: Some("2024-01-01".to_string()),
                    overview: None,
                    still_path: None,
                    runtime: None,
                },
                EpisodeRecord {
                    show_id: "s1".to_string(),
                    season_number: 1,
                    episode_number: 2,
                    name: "Ep 2".to_string(),
                    air_date: Some("2024-01-08".to_string()),
                    overview: None,
                    still_path: None,
                    runtime: None,
                },
            ],
        )
        .await
        .unwrap();

    let app = create_router(state);
    connect_via_oauth_routes(&app).await;

    // Fire 3 rapid user mutations back-to-back within debounce window
    let r1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/watchlist/s1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::OK);

    let r2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/watch/episode")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"show_id":"s1","season_number":1,"episode_number":1,"watched":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::OK);

    let r3 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/config/subscriptions")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::to_string(&SubscriptionUpdateRequest {
                        enabled_provider_ids: vec!["bbc_iplayer".to_string()],
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r3.status(), StatusCode::OK);

    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        drive.user_upload_count.load(Ordering::SeqCst),
        1,
        "Rapid mutations within quiet window must coalesce into 1 Drive upload"
    );

    // Simulate Drive outage: mutation must STILL return 200 OK while status records error
    drive.fail_uploads.store(true, Ordering::SeqCst);
    let r4 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/watch/episode")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"show_id":"s1","season_number":1,"episode_number":2,"watched":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r4.status(), StatusCode::OK);

    tokio::time::sleep(Duration::from_millis(200)).await;
    let status_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/backup/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status: CloudBackupStatusResponse = read_body_json(status_resp).await;
    assert_eq!(status.state, CloudBackupSyncState::Error);
    assert!(status.last_error.is_some());
    assert!(!status.reconnect_required);

    let _ = shutdown_tx.send(true);
}

#[tokio::test]
async fn tier2_snapshot_and_newer_tier1_overlay_restore_cleanly_with_active_worker_pool_and_disconnect(
) {
    let (_dir, engine, drive, cfg, _backup_coord, worker_coord, state, shutdown_tx) =
        setup_real_sqlite_app(Duration::from_secs(60)).await;

    // Seed show + hydrated metadata + S1E1 + S1E2
    engine
        .upsert_shows(&[ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: Some("Slough House spies.".to_string()),
            poster_url: Some("/sh.jpg".to_string()),
            provider_ids: vec!["apple_tv_plus".to_string()],
            popularity: Some(95.0),
            imdb_id: None,
            tvdb_id: None,
        }])
        .await
        .unwrap();
    engine
        .upsert_rich_show_detail(
            &RichShowDetail {
                id: "slow-horses".to_string(),
                title: "Slow Horses".to_string(),
                tagline: Some("Misfit spies saving Britain.".to_string()),
                backdrop_url: Some("/sh-bg.jpg".to_string()),
                status: Some("Returning Series".to_string()),
                is_hydrated: true,
                ..Default::default()
            },
            &[SeasonSummary {
                season_number: 1,
                episode_count: 2,
                name: "Season 1".to_string(),
                poster_url: None,
                overview: None,
            }],
            &[
                EpisodeRecord {
                    show_id: "slow-horses".to_string(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Ep 1".to_string(),
                    air_date: Some("2022-04-01".to_string()),
                    overview: None,
                    still_path: None,
                    runtime: None,
                },
                EpisodeRecord {
                    show_id: "slow-horses".to_string(),
                    season_number: 1,
                    episode_number: 2,
                    name: "Ep 2".to_string(),
                    air_date: Some("2022-04-01".to_string()),
                    overview: None,
                    still_path: None,
                    runtime: None,
                },
            ],
        )
        .await
        .unwrap();

    engine.add_to_watchlist("slow-horses").await.unwrap();
    engine
        .set_episode_watched("slow-horses", 1, 1, true)
        .await
        .unwrap();

    // Start live WorkerCoordinator to prove pause/resume works cleanly during pool hot-swap!
    let _worker_handle = spawn_worker_coordinator((*worker_coord).clone());

    let app = create_router(state);
    connect_via_oauth_routes(&app).await;

    // T0: Create Tier 2 Full DB Snapshot (only S1E1 watched)
    let db_sync_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/db/sync")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(db_sync_resp.status(), StatusCode::OK);
    assert_eq!(drive.db_upload_count.load(Ordering::SeqCst), 1);

    // T1 > T0: Watch S1E2 and sync only Tier 1 JSON
    engine
        .set_episode_watched("slow-horses", 1, 2, true)
        .await
        .unwrap();
    let user_sync_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/sync")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(user_sync_resp.status(), StatusCode::OK);

    // Wipe local database rows completely
    {
        let pool = engine.pool().await.unwrap();
        sqlx::query("DELETE FROM user_watch_history")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM watchlist")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM show_details")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM shows")
            .execute(&pool)
            .await
            .unwrap();
    }
    assert!(engine.get_watchlist_show_ids().await.unwrap().is_empty());

    // Execute POST /api/v1/backup/db/restore -> hot-swaps DB from T0 + overlays Tier 1 from T1!
    let db_restore_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/db/restore")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(db_restore_resp.status(), StatusCode::OK);
    let restore_summary: DatabaseRestoreSummary = read_body_json(db_restore_resp).await;
    assert!(restore_summary.overlay_applied);
    assert_eq!(
        restore_summary
            .user_overlay_summary
            .unwrap()
            .restored_watched_episodes,
        2
    );

    // Both T0 tagline/details AND T1 S1E2 watched are live on hot-swapped pool!
    let detail = engine
        .get_show_detail("slow-horses")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        detail.tagline.as_deref(),
        Some("Misfit spies saving Britain.")
    );
    let seasons = engine.get_show_seasons("slow-horses").await.unwrap();
    assert!(seasons[0].episodes[0].watched);
    assert!(seasons[0].episodes[1].watched);

    // Test Disconnect preserves local DB and remote Drive backup files!
    let disc_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/google/disconnect")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(disc_resp.status(), StatusCode::OK);
    let disc_status: CloudBackupStatusResponse = read_body_json(disc_resp).await;
    assert_eq!(disc_status.state, CloudBackupSyncState::Disconnected);
    assert!(!disc_status.config.is_connected);
    assert!(!cfg.get_google_drive_config().await.unwrap().is_connected());
    assert!(engine.is_in_watchlist("slow-horses").await.unwrap());
    assert!(drive
        .json_files
        .read()
        .await
        .contains_key(DRIVE_USER_BACKUP_FILE_NAME));
    assert!(drive
        .binary_files
        .read()
        .await
        .contains_key(DRIVE_DB_SNAPSHOT_FILE_NAME));

    worker_coord.shutdown();
    let _ = shutdown_tx.send(true);
}

#[tokio::test]
async fn invalid_grant_sets_reconnect_required_and_halts_auto_sync() {
    let (_dir, engine, drive, cfg, _backup_coord, _worker_coord, state, shutdown_tx) =
        setup_real_sqlite_app(Duration::from_millis(50)).await;

    cfg.set_google_drive_config(&shared::models::GoogleDriveConfig {
        client_id: Some("cid".to_string()),
        client_secret: Some("csec".to_string()),
        refresh_token: Some("revoked_token".to_string()),
        account_email: Some("revoked@example.com".to_string()),
        auto_sync_enabled: true,
        ..Default::default()
    })
    .await
    .unwrap();

    let app = create_router(state);

    let sync_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/sync")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sync_resp.status(), StatusCode::BAD_GATEWAY);

    let status_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/backup/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status: CloudBackupStatusResponse = read_body_json(status_resp).await;
    assert!(status.reconnect_required);
    assert_eq!(status.state, CloudBackupSyncState::Error);
    assert!(status
        .last_error
        .as_deref()
        .is_some_and(|e| e.contains("invalid_grant")));

    // Automated debounced sync must stay halted while reconnect_required is true
    engine
        .upsert_shows(&[ShowSearchResult {
            id: "s-rev".to_string(),
            title: "Revoked Test".to_string(),
            release_year: Some(2024),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: Some(1.0),
            imdb_id: None,
            tvdb_id: None,
        }])
        .await
        .unwrap();
    let wl_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/watchlist/s-rev")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wl_resp.status(), StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert_eq!(drive.user_upload_count.load(Ordering::SeqCst), 0);

    // Reconnecting clears reconnect_required and last_error
    connect_via_oauth_routes(&app).await;
    let recovered_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/backup/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let recovered: CloudBackupStatusResponse = read_body_json(recovered_resp).await;
    assert!(!recovered.reconnect_required);
    assert_eq!(recovered.state, CloudBackupSyncState::Idle);
    assert_eq!(recovered.last_error, None);

    let _ = shutdown_tx.send(true);
}

#[tokio::test]
async fn oauth_callback_rejects_email_only_token_missing_drive_scope() {
    let (_dir, _engine, _drive, config, _backup_coord, _worker_coord, state, shutdown_tx) =
        setup_real_sqlite_app(Duration::from_millis(80)).await;
    let app = create_router(state);

    let cfg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/backup/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"client_id":"test-client-id","client_secret":"test-client-secret"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cfg_resp.status(), StatusCode::OK);

    let auth_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/backup/google/auth-url")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(auth_resp.status(), StatusCode::OK);
    let auth: GoogleAuthUrlResponse = read_body_json(auth_resp).await;

    let cb_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/backup/google/callback?code=missing_drive_scope&state={}",
                    auth.state
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cb_resp.status(), StatusCode::BAD_REQUEST);
    let html_bytes = cb_resp.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8_lossy(&html_bytes);
    assert!(html.contains("Google Drive Permission Required"));
    assert!(html.contains("Google Drive access checkbox"));

    let status_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/backup/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(status_resp.status(), StatusCode::OK);
    let status: CloudBackupStatusResponse = read_body_json(status_resp).await;
    assert!(!status.config.is_connected);
    assert_eq!(status.state, CloudBackupSyncState::Error);
    assert!(status
        .last_error
        .as_deref()
        .is_some_and(|e| e.contains("Google Drive permission")));

    let stored_cfg = config.get_google_drive_config().await.unwrap();
    assert_eq!(stored_cfg.refresh_token, None);

    let _ = shutdown_tx.send(true);
}
