use crate::create_router;
use crate::state::ServerState;
use axum::Router;

/// The assembled TellyWatch application containing the application state and router.
#[derive(Clone)]
pub struct TellywatchApp {
    pub state: ServerState,
    pub router: Router,
}

impl TellywatchApp {
    /// Creates a new `TellywatchApp` assembling the given server state and Axum router.
    pub fn new(state: ServerState) -> Self {
        let router = create_router(state.clone());
        Self { state, router }
    }

    /// Returns a reference to the shared `ServerState`.
    pub fn state(&self) -> &ServerState {
        &self.state
    }

    /// Returns a reference to the configured `Router`.
    pub fn router(&self) -> &Router {
        &self.router
    }

    /// Consumes the application and returns the inner `Router`.
    pub fn into_router(self) -> Router {
        self.router
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{Request, StatusCode};
    use engine::MockStorageEngine;
    use std::sync::Arc;
    use tower::ServiceExt;

    mod when_assembling_application {
        use super::*;

        mod given_server_state {
            use super::*;

            #[tokio::test]
            async fn then_state_is_retained_and_router_handles_routes() {
                let mock_engine = Arc::new(MockStorageEngine::new());
                let state = ServerState::with_engine(mock_engine);
                let app = TellywatchApp::new(state.clone());

                assert_eq!(app.state().uptime_seconds(), state.uptime_seconds());

                let request = Request::builder()
                    .uri("/api/v1/health")
                    .body(axum::body::Body::empty())
                    .unwrap();
                let response = app.router().clone().oneshot(request).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
            }

            #[tokio::test]
            async fn then_into_router_consumes_app_and_handles_routes() {
                let mock_engine = Arc::new(MockStorageEngine::new());
                let state = ServerState::with_engine(mock_engine);
                let app = TellywatchApp::new(state.clone());

                let request = Request::builder()
                    .uri("/api/v1/health")
                    .body(axum::body::Body::empty())
                    .unwrap();
                let response = app.into_router().oneshot(request).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
            }
        }
    }
}
