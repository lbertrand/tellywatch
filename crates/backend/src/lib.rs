pub mod assets;
pub mod launcher;
pub mod routes;
pub mod state;

use axum::{routing::get, Router};

pub use assets::{static_asset_handler, EmbeddedAssets};
pub use launcher::{BrowserLauncher, LauncherError, NoopBrowserLauncher, SystemBrowserLauncher};
pub use routes::{
    get_config_handler, get_subscriptions_handler, health_handler, set_config_handler,
    update_subscriptions_handler, ConfigState, SubscriptionState,
};
pub use state::ServerState;

/// Constructs the Axum application router with health endpoint, config endpoints, and static asset fallback.
pub fn create_router(state: ServerState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health_handler))
        .route(
            "/api/v1/config",
            get(get_config_handler).post(set_config_handler),
        )
        .route(
            "/api/v1/config/subscriptions",
            get(get_subscriptions_handler).post(update_subscriptions_handler),
        )
        .fallback(static_asset_handler)
        .with_state(state)
}

/// Prepares the Axum router and triggers browser launch for a target address.
pub fn prepare_server<L: BrowserLauncher>(
    state: ServerState,
    addr: std::net::SocketAddr,
    launcher: &L,
) -> (String, Router) {
    let url = format!("http://{addr}");
    if let Err(error) = launcher.open_url(&url) {
        tracing::warn!("Failed to open system browser: {error}");
    }
    let app = create_router(state);
    (url, app)
}

/// Listens for termination signals (Ctrl+C / SIGINT, and SIGTERM on Unix).
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!("Failed to install Ctrl+C signal handler: {error}");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!("Failed to install SIGTERM signal handler: {error}");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            tracing::info!("Received SIGINT (Ctrl+C), initiating graceful shutdown...");
        },
        _ = terminate => {
            tracing::info!("Received SIGTERM, initiating graceful shutdown...");
        },
    }
}

/// Runs the Axum HTTP server with graceful shutdown driven by a custom shutdown future.
pub async fn run_server_with_shutdown<L: BrowserLauncher, F>(
    state: ServerState,
    listener: tokio::net::TcpListener,
    launcher: L,
    signal: F,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let addr = listener.local_addr()?;
    let (_url, app) = prepare_server(state, addr, &launcher);
    axum::serve(listener, app)
        .with_graceful_shutdown(signal)
        .await?;
    tracing::info!("Axum server shutdown complete");
    Ok(())
}

/// Runs the Axum HTTP server with a dependency-injected `BrowserLauncher`.
///
/// WHEN server starts successfully, it SHALL invoke `BrowserLauncher::open_url(...)`
/// with the bound HTTP address before serving web traffic.
pub async fn run_server_with_launcher<L: BrowserLauncher>(
    state: ServerState,
    listener: tokio::net::TcpListener,
    launcher: L,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_with_shutdown(state, listener, launcher, shutdown_signal()).await
}

/// Runs the Axum HTTP server using the default `SystemBrowserLauncher`.
pub async fn run_server(
    state: ServerState,
    listener: tokio::net::TcpListener,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_with_launcher(state, listener, SystemBrowserLauncher).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{Request, StatusCode};
    use engine::MockStorageEngine;
    use http_body_util::BodyExt;
    use shared::models::{DbStatus, HealthResponse, HealthStatus};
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

            // Trunk generates content-hashed filenames (e.g. main-<hash>.css).
            // Discover the actual filename from the embedded assets at compile time.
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

            // Make an HTTP request to verify the server is listening
            let client = reqwest_like_get(addr, "/api/v1/health").await;
            assert!(client.is_ok());

            // Trigger shutdown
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

            // Connect TCP stream and send request
            let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
            let request =
                format!("GET /api/v1/health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
            stream.write_all(request.as_bytes()).await.unwrap();

            // Read until headers are received (confirming in-flight request processing)
            let mut buffer = [0u8; 128];
            let bytes_read = stream.read(&mut buffer).await.unwrap();
            let initial_chunk = String::from_utf8_lossy(&buffer[..bytes_read]);
            assert!(initial_chunk.contains("HTTP/1.1 200 OK"));

            // Trigger shutdown while the response is actively being received
            let _ = shutdown_tx.send(());

            // Read the remainder of the response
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

        async fn reqwest_like_get(
            addr: std::net::SocketAddr,
            path: &str,
        ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut stream = tokio::net::TcpStream::connect(addr).await?;
            let request =
                format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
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

        // Pragmatic Exclusion (Effectful OS Process): `run_server` defaults to `SystemBrowserLauncher`
        // which triggers `webbrowser::open()`. Top-level server serving and request dispatching is verified
        // headlessly above using `NoopBrowserLauncher` in `run_server_with_launcher_starts_and_serves`.
    }
}
