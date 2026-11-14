use axum::http::{Request, StatusCode};
use axum::Router;
use backend::{
    create_router, prepare_server, run_server_with_launcher, run_server_with_shutdown,
    shutdown_signal, BrowserLauncher, EmbeddedAssets, LauncherError, NoopBrowserLauncher,
    ServerState,
};
use engine::MockStorageEngine;
use http_body_util::BodyExt;
use shared::models::{DbStatus, HealthResponse, HealthStatus, SystemStatusResponse};
use std::sync::Arc;
use tower::ServiceExt;

fn setup_test_app_with_status(db_status: DbStatus) -> (Router, Arc<MockStorageEngine>) {
    let mock_engine = Arc::new(MockStorageEngine::new().with_health_status(db_status));
    let state = ServerState::with_engine(mock_engine.clone());
    let app = create_router(state);
    (app, mock_engine)
}

mod when_querying_health_endpoint {
    use super::*;

    #[tokio::test]
    async fn returns_200_ok_and_connected_status_with_mock_engine() {
        let (app, _) = setup_test_app_with_status(DbStatus::Connected);

        let request = Request::builder()
            .uri("/api/v1/health")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
        let health: HealthResponse = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(health.status, HealthStatus::Ok);
        assert_eq!(health.database, DbStatus::Connected);
        assert!(!health.version.is_empty());
    }

    #[tokio::test]
    async fn returns_200_ok_and_degraded_status_when_database_is_disconnected() {
        let (app, _) = setup_test_app_with_status(DbStatus::Disconnected);

        let request = Request::builder()
            .uri("/api/v1/health")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
        let health: HealthResponse = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(health.status, HealthStatus::Degraded);
        assert_eq!(health.database, DbStatus::Disconnected);
    }

    #[tokio::test]
    async fn returns_200_ok_and_degraded_status_when_database_reports_error() {
        let err_status = DbStatus::Error("connection reset".into());
        let (app, _) = setup_test_app_with_status(err_status.clone());

        let request = Request::builder()
            .uri("/api/v1/health")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
        let health: HealthResponse = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(health.status, HealthStatus::Degraded);
        assert_eq!(health.database, err_status);
    }

    #[tokio::test]
    async fn returns_200_ok_and_down_status_when_engine_check_fails() {
        struct FailingEngine;
        #[async_trait::async_trait]
        impl engine::StorageEngine for FailingEngine {
            async fn initialize(&self) -> Result<(), shared::models::EngineError> {
                Ok(())
            }
            async fn check_health(&self) -> Result<DbStatus, shared::models::EngineError> {
                Err(shared::models::EngineError::DatabaseError(
                    "pool exhausted".into(),
                ))
            }
        }

        let state = ServerState::with_engine(Arc::new(FailingEngine));
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/health")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
        let health: HealthResponse = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(health.status, HealthStatus::Down);
        assert_eq!(
            health.database,
            DbStatus::Error("Database error: pool exhausted".into())
        );
    }
}

mod when_querying_status_endpoint {
    use super::*;

    #[tokio::test]
    async fn returns_200_ok_and_unified_status_with_mock_engine() {
        let (app, _) = setup_test_app_with_status(DbStatus::Connected);

        let request = Request::builder()
            .uri("/api/v1/status")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
        let status: SystemStatusResponse = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(status.health.status, HealthStatus::Ok);
        assert_eq!(status.health.database, DbStatus::Connected);
        assert_eq!(status.catalog.total_shows, 0);
        assert!(status.watchlist_show_ids.is_empty());
    }
}

mod when_requesting_static_assets {
    use super::*;

    #[tokio::test]
    async fn serves_embedded_index_html_at_root() {
        let (app, _) = setup_test_app_with_status(DbStatus::Connected);

        let request = Request::builder()
            .uri("/")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response.headers().get("content-type").unwrap();
        assert!(content_type.to_str().unwrap().contains("text/html"));
    }

    #[tokio::test]
    async fn serves_css_asset_with_correct_content_type() {
        let (app, _) = setup_test_app_with_status(DbStatus::Connected);

        let css_filename = EmbeddedAssets::iter()
            .find(|name| name.ends_with(".css"))
            .expect("At least one .css file must be embedded from trunk build");
        let uri_str = format!("/{css_filename}");

        let request = Request::builder()
            .uri(uri_str.as_str())
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response.headers().get("content-type").unwrap();
        assert!(content_type.to_str().unwrap().contains("text/css"));
    }

    #[tokio::test]
    async fn falls_back_to_index_html_for_unknown_routes() {
        let (app, _) = setup_test_app_with_status(DbStatus::Connected);

        let request = Request::builder()
            .uri("/some/unknown/client/route")
            .body(axum::body::Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response.headers().get("content-type").unwrap();
        assert!(content_type.to_str().unwrap().contains("text/html"));
    }

    #[tokio::test]
    async fn serves_tellywatch_brand_logo_and_icon_endpoints() {
        let (app, _) = setup_test_app_with_status(DbStatus::Connected);

        let req_logo = Request::builder()
            .uri("/tellywatch-logo.png")
            .body(axum::body::Body::empty())
            .unwrap();
        let res_logo = app.clone().oneshot(req_logo).await.unwrap();
        assert_eq!(res_logo.status(), StatusCode::OK);
        let ct_logo = res_logo.headers().get("content-type").unwrap();
        assert!(ct_logo.to_str().unwrap().contains("image/png"));

        let req_icon = Request::builder()
            .uri("/tellywatch-icon.svg")
            .body(axum::body::Body::empty())
            .unwrap();
        let res_icon = app.oneshot(req_icon).await.unwrap();
        assert_eq!(res_icon.status(), StatusCode::OK);
        let ct_icon = res_icon.headers().get("content-type").unwrap();
        assert!(ct_icon.to_str().unwrap().contains("image/svg+xml"));
    }
}

mod when_testing_server_lifecycle {
    use super::*;

    #[derive(Default, Clone)]
    struct TestBrowserLauncher {
        launched_url: Arc<std::sync::Mutex<Option<String>>>,
    }

    impl BrowserLauncher for TestBrowserLauncher {
        fn open_url(&self, url: &str) -> Result<(), LauncherError> {
            let mut guard = self.launched_url.lock().unwrap();
            *guard = Some(url.to_string());
            Ok(())
        }
    }

    #[test]
    fn binary_initialization_with_noop_browser_launcher_opens_no_system_browser() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let addr = "127.0.0.1:9090".parse().unwrap();

        let (url, _app) = prepare_server(state, addr, &NoopBrowserLauncher);

        assert_eq!(url, "http://127.0.0.1:9090");
    }

    #[test]
    fn binary_initialization_invokes_browser_launcher_with_bound_url() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let addr = "127.0.0.1:9090".parse().unwrap();
        let expected_url = format!("http://{addr}");

        let launcher = TestBrowserLauncher::default();
        let launched_url_arc = launcher.launched_url.clone();

        let (url, _app) = prepare_server(state, addr, &launcher);

        assert_eq!(url, expected_url);
        let launched = launched_url_arc.lock().unwrap();
        assert_eq!(launched.as_deref(), Some(expected_url.as_str()));
    }

    #[tokio::test]
    async fn starts_and_serves_until_shutdown_signal() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();

        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(async move {
            let serve_fut = run_server_with_launcher(state, listener, NoopBrowserLauncher);
            tokio::select! {
                result = serve_fut => result,
                _ = rx => Ok(()),
            }
        });

        let _ = tx.send(());
        let result = handle.await.unwrap();
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn run_server_with_shutdown_terminates_gracefully_when_signal_triggers() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let server_handle = tokio::spawn(async move {
            run_server_with_shutdown(state, listener, NoopBrowserLauncher, async move {
                let _ = shutdown_rx.await;
            })
            .await
        });

        let client = reqwest_like_get(addr, "/api/v1/health").await;
        assert!(client.is_ok());

        let _ = shutdown_tx.send(());
        let result = server_handle.await.unwrap();
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn run_server_with_shutdown_allows_in_flight_requests_to_complete() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let server_handle = tokio::spawn(async move {
            run_server_with_shutdown(state, listener, NoopBrowserLauncher, async move {
                let _ = shutdown_rx.await;
            })
            .await
        });

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let request =
            format!("GET /api/v1/health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();

        let mut buffer = [0u8; 128];
        let bytes_read = stream.read(&mut buffer).await.unwrap();
        let initial_chunk = String::from_utf8_lossy(&buffer[..bytes_read]);
        assert!(initial_chunk.contains("HTTP/1.1 200 OK"));

        let _ = shutdown_tx.send(());

        let mut remainder = String::new();
        stream.read_to_string(&mut remainder).await.unwrap();
        let full_response = format!("{initial_chunk}{remainder}");
        assert!(full_response.contains("\"status\":\"ok\""));

        let result = server_handle.await.unwrap();
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn shutdown_signal_future_is_constructible_and_cancellable() {
        let signal_fut = shutdown_signal();
        tokio::select! {
            _ = signal_fut => panic!("Signal should not fire without OS signal"),
            _ = tokio::time::sleep(std::time::Duration::from_millis(50)) => {}
        }
    }

    pub(crate) async fn reqwest_like_get(
        addr: std::net::SocketAddr,
        path: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr).await?;
        let request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await?;
        let mut response = String::new();
        stream.read_to_string(&mut response).await?;
        Ok(response)
    }

    struct FailingBrowserLauncher;
    impl BrowserLauncher for FailingBrowserLauncher {
        fn open_url(&self, _url: &str) -> Result<(), LauncherError> {
            Err(LauncherError::OpenFailed(
                "simulated browser failure".into(),
            ))
        }
    }

    #[test]
    fn prepare_server_handles_launcher_error_gracefully() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let addr = "127.0.0.1:9090".parse().unwrap();
        let (url, _app) = prepare_server(state, addr, &FailingBrowserLauncher);
        assert_eq!(url, "http://127.0.0.1:9090");
    }

    #[tokio::test]
    async fn run_server_with_launcher_starts_and_serves() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let serve_handle = tokio::spawn(async move {
            let _ = run_server_with_launcher(state, listener, NoopBrowserLauncher).await;
        });

        let response = reqwest_like_get(addr, "/api/v1/health").await.unwrap();
        assert!(response.contains("200 OK"));
        serve_handle.abort();
    }
}

mod when_spawning_tmdb_seeder_worker {
    use super::*;
    use backend::spawn_tmdb_seeder_worker;
    use engine::MockCatalogStore;
    use engine::MockTmdbSeeder;
    use shared::models::SyncOutcome;

    #[tokio::test]
    async fn background_worker_spawns_and_completes_without_crashing() {
        let mock_seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Success));
        let mock_store = Arc::new(MockCatalogStore::new());

        let handle = spawn_tmdb_seeder_worker(mock_seeder.clone(), mock_store.clone());
        let res = handle.await;
        assert!(res.is_ok());
        assert_eq!(mock_seeder.call_count(), 1);
    }

    #[tokio::test]
    async fn background_worker_handles_offline_outcome_gracefully() {
        let mock_seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Failed(
            "Offline: network unreachable".to_string(),
        )));
        let mock_store = Arc::new(MockCatalogStore::new());

        let handle = spawn_tmdb_seeder_worker(mock_seeder.clone(), mock_store.clone());
        let res = handle.await;
        assert!(res.is_ok());
        assert_eq!(mock_seeder.call_count(), 1);
    }
}

mod when_spawning_tmdb_prefetch_worker {
    use super::*;
    use backend::spawn_tmdb_prefetch_worker;
    use engine::cache::MockImageStore;
    use engine::tmdb::mock_enricher::MockCatalogEnricher;
    use engine::MockCatalogStore;

    #[tokio::test]
    async fn background_worker_spawns_and_completes_without_crashing() {
        let mock_enricher = Arc::new(MockCatalogEnricher::new());
        let mock_store = Arc::new(MockCatalogStore::new());
        let mock_image_store = Arc::new(MockImageStore::new());

        let handle = spawn_tmdb_prefetch_worker(
            mock_enricher.clone(),
            mock_store.clone(),
            mock_image_store.clone(),
        );
        let res = handle.await;
        assert!(res.is_ok());
        assert_eq!(mock_enricher.call_count(), 1);
    }

    #[tokio::test]
    async fn background_worker_handles_offline_outcome_gracefully() {
        let mock_enricher = Arc::new(MockCatalogEnricher::new().with_offline(true));
        let mock_store = Arc::new(MockCatalogStore::new());
        let mock_image_store = Arc::new(MockImageStore::new());

        let handle = spawn_tmdb_prefetch_worker(
            mock_enricher.clone(),
            mock_store.clone(),
            mock_image_store.clone(),
        );
        let res = handle.await;
        assert!(res.is_ok());
        assert_eq!(mock_enricher.call_count(), 1);
    }
}

mod when_monitoring_parent_process_termination {
    use super::*;
    use crate::when_testing_server_lifecycle::reqwest_like_get;
    use backend::{
        spawn_parent_death_watcher, spawn_parent_death_watcher_with_checker, ProcessLivenessChecker,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    struct TestLivenessDouble {
        alive: Arc<AtomicBool>,
    }

    impl ProcessLivenessChecker for TestLivenessDouble {
        fn is_process_alive(&self, _pid: u32) -> bool {
            self.alive.load(Ordering::SeqCst)
        }
    }

    #[tokio::test]
    async fn server_shuts_down_cleanly_when_parent_death_watcher_signals() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();

        let alive_flag = Arc::new(AtomicBool::new(true));
        let checker = TestLivenessDouble {
            alive: alive_flag.clone(),
        };

        let watcher =
            spawn_parent_death_watcher_with_checker(99999, Duration::from_millis(10), checker);
        let shutdown_fut = async move {
            tokio::select! {
                _ = shutdown_signal() => {},
                _ = watcher => {},
            }
        };

        let server_handle = tokio::spawn(async move {
            run_server_with_shutdown(state, listener, NoopBrowserLauncher, shutdown_fut).await
        });

        // Trigger parent death
        tokio::time::sleep(Duration::from_millis(20)).await;
        alive_flag.store(false, Ordering::SeqCst);

        let result = tokio::time::timeout(Duration::from_secs(2), server_handle).await;
        assert!(
            result.is_ok(),
            "Server must terminate within 2 seconds of parent death"
        );
        assert!(result.unwrap().unwrap().is_ok());
    }

    #[tokio::test]
    async fn server_remains_serving_while_parent_is_alive() {
        let mock_engine =
            Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(mock_engine);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let my_pid = std::process::id();
        let watcher = spawn_parent_death_watcher(my_pid, Duration::from_millis(20));

        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown_fut = async move {
            tokio::select! {
                _ = stop_rx => {},
                _ = watcher => {},
            }
        };

        let server_handle = tokio::spawn(async move {
            run_server_with_shutdown(state, listener, NoopBrowserLauncher, shutdown_fut).await
        });

        // Confirm server is running and responds to HTTP requests
        tokio::time::sleep(Duration::from_millis(50)).await;
        let client_res = reqwest_like_get(addr, "/api/v1/health").await;
        assert!(client_res.is_ok());

        // Clean up server
        let _ = stop_tx.send(());
        let _ = server_handle.await;
    }
}
