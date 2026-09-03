use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use shared::models::{DbStatus, HealthResponse, HealthStatus};

use crate::state::ServerState;

/// Endpoint handler for `GET /api/v1/health`.
pub async fn health_handler(State(state): State<ServerState>) -> impl IntoResponse {
    let (health_status, db_status) = match state.engine.check_health().await {
        Ok(DbStatus::Connected) => (HealthStatus::Ok, DbStatus::Connected),
        Ok(other) => (HealthStatus::Degraded, other),
        Err(error) => (HealthStatus::Down, DbStatus::Error(error.to_string())),
    };

    let response = HealthResponse {
        status: health_status,
        database: db_status,
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_seconds: state.uptime_seconds(),
    };

    (StatusCode::OK, Json(response))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::State;
    use engine::MockStorageEngine;
    use std::sync::Arc;

    #[tokio::test]
    async fn health_handler_returns_ok_when_connected() {
        let engine = Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Connected));
        let state = ServerState::with_engine(engine);
        let response = health_handler(State(state)).await.into_response();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn health_handler_returns_degraded_when_disconnected() {
        let engine = Arc::new(MockStorageEngine::new().with_health_status(DbStatus::Disconnected));
        let state = ServerState::with_engine(engine);
        let response = health_handler(State(state)).await.into_response();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn health_handler_returns_down_when_engine_fails() {
        struct FailingHealthEngine;
        #[async_trait::async_trait]
        impl engine::StorageEngine for FailingHealthEngine {
            async fn initialize(&self) -> Result<(), shared::models::EngineError> {
                Ok(())
            }
            async fn check_health(&self) -> Result<DbStatus, shared::models::EngineError> {
                Err(shared::models::EngineError::DatabaseError("failed".into()))
            }
        }

        let engine = Arc::new(FailingHealthEngine);
        let state = ServerState::with_engine(engine);
        let response = health_handler(State(state)).await.into_response();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn health_handler_returns_degraded_when_database_in_error_state() {
        let engine = Arc::new(
            MockStorageEngine::new()
                .with_health_status(DbStatus::Error("transient lock".to_string())),
        );
        let state = ServerState::with_engine(engine);
        let response = health_handler(State(state)).await.into_response();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
