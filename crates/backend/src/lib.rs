pub mod assets;
pub mod launcher;
pub mod routes;
pub mod state;

use axum::{routing::get, Router};

pub use assets::{static_asset_handler, EmbeddedAssets};
pub use launcher::{BrowserLauncher, LauncherError, NoopBrowserLauncher, SystemBrowserLauncher};
pub use routes::health_handler;
pub use state::ServerState;

/// Constructs the Axum application router with health endpoint and static asset fallback.
pub fn create_router(state: ServerState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health_handler))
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
    if let Err(err) = launcher.open_url(&url) {
        tracing::warn!("Failed to open system browser: {err}");
    }
    let app = create_router(state);
    (url, app)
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
    let addr = listener.local_addr()?;
    let (_url, app) = prepare_server(state, addr, &launcher);
    axum::serve(listener, app).await?;
    Ok(())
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
        let state = ServerState::new(mock_engine.clone());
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

            let state = ServerState::new(Arc::new(FailingEngine));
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
            let state = ServerState::new(mock_engine);
            let addr = "127.0.0.1:9090".parse().unwrap();

            let (url, _app) = prepare_server(state, addr, &NoopBrowserLauncher);

            assert_eq!(url, "http://127.0.0.1:9090");
        }

        #[test]
        fn binary_initialization_invokes_browser_launcher_with_bound_url() {
            let mock_engine =
                Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
            let state = ServerState::new(mock_engine);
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
            let state = ServerState::new(mock_engine);
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();

            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let handle = tokio::spawn(async move {
                let serve_fut = run_server_with_launcher(state, listener, NoopBrowserLauncher);
                tokio::select! {
                    res = serve_fut => res,
                    _ = rx => Ok(()),
                }
            });

            let _ = tx.send(());
            let result = handle.await.unwrap();
            assert!(result.is_ok());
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
            let state = ServerState::new(mock_engine);
            let addr = "127.0.0.1:9090".parse().unwrap();
            let (url, _app) = prepare_server(state, addr, &FailingBrowserLauncher);
            assert_eq!(url, "http://127.0.0.1:9090");
        }
    }
}
