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
