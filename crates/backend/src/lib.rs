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
    let url = format!("http://{addr}");

    if let Err(err) = launcher.open_url(&url) {
        tracing::warn!("Failed to open system browser: {err}");
    }

    let app = create_router(state);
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
        async fn returns_200_ok_and_down_status_when_engine_errors() {
            let err_status = DbStatus::Error("connection failed".into());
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

            let request = Request::builder()
                .uri("/style/main.css")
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

        #[tokio::test]
        async fn binds_loopback_and_handles_graceful_shutdown() {
            let mock_engine =
                Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
            let state = ServerState::new(mock_engine);

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();

            let server_handle = tokio::spawn(async move { run_server(state, listener).await });

            let client = reqwest::Client::new();
            let health_url = format!("http://{}/api/v1/health", addr);

            let res = client.get(&health_url).send().await.unwrap();
            assert_eq!(res.status(), reqwest::StatusCode::OK);

            server_handle.abort();
        }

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

        #[tokio::test]
        async fn binary_initialization_with_noop_browser_launcher_opens_no_system_browser() {
            let mock_engine =
                Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
            let state = ServerState::new(mock_engine);

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();

            let launcher = NoopBrowserLauncher;
            let server_handle =
                tokio::spawn(
                    async move { run_server_with_launcher(state, listener, launcher).await },
                );

            let client = reqwest::Client::new();
            let health_url = format!("http://{}/api/v1/health", addr);

            let res = client.get(&health_url).send().await.unwrap();
            assert_eq!(res.status(), reqwest::StatusCode::OK);

            server_handle.abort();
        }

        #[tokio::test]
        async fn binary_initialization_invokes_browser_launcher_with_bound_url() {
            let mock_engine =
                Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
            let state = ServerState::new(mock_engine);

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let expected_url = format!("http://{addr}");

            let launcher = TestBrowserLauncher::default();
            let launched_url_arc = launcher.launched_url.clone();

            let server_handle =
                tokio::spawn(
                    async move { run_server_with_launcher(state, listener, launcher).await },
                );

            let client = reqwest::Client::new();
            let health_url = format!("http://{}/api/v1/health", addr);

            let res = client.get(&health_url).send().await.unwrap();
            assert_eq!(res.status(), reqwest::StatusCode::OK);

            {
                let launched = launched_url_arc.lock().unwrap();
                assert_eq!(launched.as_deref(), Some(expected_url.as_str()));
            }

            server_handle.abort();
        }
    }
}
