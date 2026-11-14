use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use shared::models::{
    CatalogStatusResponse, DbStatus, HealthResponse, HealthStatus, SystemStatusResponse,
};

use crate::state::ServerState;

/// Endpoint handler for `GET /api/v1/status`.
/// Returns combined system health, catalog status, worker telemetry, and watchlist show IDs.
pub async fn system_status_handler(
    State(state): State<ServerState>,
) -> Result<Json<SystemStatusResponse>, (StatusCode, String)> {
    // 1. System Health
    let (health_status, db_status) = match state.engine.check_health().await {
        Ok(DbStatus::Connected) => (HealthStatus::Ok, DbStatus::Connected),
        Ok(other) => (HealthStatus::Degraded, other),
        Err(error) => (HealthStatus::Down, DbStatus::Error(error.to_string())),
    };

    let health = HealthResponse {
        status: health_status,
        database: db_status,
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_seconds: state.uptime_seconds(),
    };

    // 2. Catalog Status (using 5-second in-memory cache to prevent database load on rapid polling)
    let stats = state
        .get_cached_catalog_stats()
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve catalog stats: {error}"),
            )
        })?;

    let sync_metadata = state
        .catalog_store
        .get_sync_metadata()
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve sync metadata: {error}"),
            )
        })?;

    let is_syncing = state.tmdb_seeder.is_syncing();

    let worker_lanes = state
        .coordinator
        .as_ref()
        .map(|c| c.get_telemetry())
        .unwrap_or_else(crate::worker::WorkerCoordinator::default_telemetry);

    let catalog = CatalogStatusResponse {
        total_shows: stats.total_shows,
        last_synced_at: stats.last_synced_at.clone(),
        sync_metadata,
        pending_updates: stats.pending_updates,
        stats,
        is_syncing,
        worker_lanes,
    };

    // 3. Watchlist Show IDs
    let watchlist_show_ids = state
        .watchlist_store
        .get_watchlist_show_ids()
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve watchlist show IDs: {error}"),
            )
        })?;

    Ok(Json(SystemStatusResponse {
        health,
        catalog,
        watchlist_show_ids,
    }))
}
