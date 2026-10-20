use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use shared::models::ShowSearchResult;

pub use crate::state::CatalogState;

/// Query parameters for show search.
#[derive(Debug, Default, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

/// Query parameters for catalog synchronization.
#[derive(Debug, Default, Deserialize)]
pub struct SyncQuery {
    #[serde(default)]
    pub force: bool,
}

pub use shared::models::{CatalogStatusResponse, SyncResponse};

/// Searches the show catalog by query string via FTS5 index.
///
/// WHEN GET `/api/v1/shows/search?q=query` is requested:
/// - If `q` is non-empty, queries `CatalogStore::search_shows`.
/// - If `q` is empty or missing, returns an empty array with 200 OK.
pub async fn search_shows_handler(
    State(state): State<CatalogState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<ShowSearchResult>>, (StatusCode, String)> {
    let search_query = query.q.as_deref().unwrap_or("").trim();
    if search_query.len() < 2 {
        return Ok(Json(Vec::new()));
    }

    match state
        .catalog_enricher
        .enrich_query(
            search_query,
            state.catalog_store.clone(),
            state.image_store.clone(),
        )
        .await
    {
        Ok(results) => Ok(Json(results)),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to search shows: {error}"),
        )),
    }
}

/// Alias for `search_shows_handler`.
pub use search_shows_handler as search_handler;

/// Retrieves a single show by its unique identifier.
///
/// WHEN GET `/api/v1/shows/{id}` is requested:
/// - Queries `CatalogStore::get_show_by_id`.
/// - Returns 200 OK with `ShowSearchResult` if found.
/// - Returns 404 NOT FOUND if show is not present.
pub async fn get_show_handler(
    State(state): State<CatalogState>,
    Path(id): Path<String>,
) -> Result<Json<ShowSearchResult>, (StatusCode, String)> {
    match state.catalog_store.get_show_by_id(&id).await {
        Ok(Some(show)) => Ok(Json(show)),
        Ok(None) => Err((StatusCode::NOT_FOUND, format!("Show not found: {id}"))),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve show: {error}"),
        )),
    }
}

/// Retrieves the current catalog statistics and synchronization metadata.
///
/// WHEN GET `/api/v1/catalog/status` is requested:
/// - Fetches `CatalogStats` and `CatalogSyncMetadata` from `CatalogStore`.
/// - Returns 200 OK with `CatalogStatusResponse`.
pub async fn get_catalog_status_handler(
    State(state): State<CatalogState>,
) -> Result<Json<CatalogStatusResponse>, (StatusCode, String)> {
    let stats = state
        .catalog_store
        .get_catalog_stats()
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

    Ok(Json(CatalogStatusResponse {
        total_shows: stats.total_shows,
        last_synced_at: stats.last_synced_at.clone(),
        sync_metadata,
        pending_updates: stats.pending_updates,
        stats,
        is_syncing,
        worker_lanes,
    }))
}

/// Alias for `get_catalog_status_handler`.
pub use get_catalog_status_handler as catalog_status_handler;

/// Triggers manual catalog synchronization with TMDB cumulative snapshot.
///
/// WHEN POST `/api/v1/catalog/sync?force=true` is requested:
/// - Invokes `TmdbSeeder::sync_catalog` with the specified `force` flag.
/// - Returns 200 OK with `SyncResponse`.
pub async fn sync_catalog_handler(
    State(state): State<CatalogState>,
    Query(query): Query<SyncQuery>,
) -> Result<Json<SyncResponse>, (StatusCode, String)> {
    if state.tmdb_seeder.is_syncing() {
        return Err((
            StatusCode::CONFLICT,
            "Catalog synchronization already in progress".to_string(),
        ));
    }

    match state
        .tmdb_seeder
        .sync_catalog(&*state.catalog_store, query.force)
        .await
    {
        Ok(outcome) => Ok(Json(SyncResponse {
            status: "ok".to_string(),
            outcome,
        })),
        Err(shared::models::EngineError::Conflict(msg)) => Err((StatusCode::CONFLICT, msg)),
        Err(error) => {
            let err_msg = error.to_string();
            if err_msg.contains("already in progress") {
                Err((StatusCode::CONFLICT, err_msg))
            } else {
                Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to synchronize catalog: {error}"),
                ))
            }
        }
    }
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
