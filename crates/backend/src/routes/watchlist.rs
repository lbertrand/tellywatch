use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use shared::models::{ShowProgress, WatchlistEntry};

pub use crate::state::WatchlistState;

/// Payload for marking an episode watched or unwatched.
#[derive(Debug, Deserialize)]
pub struct EpisodeWatchPayload {
    pub show_id: String,
    pub season_number: u32,
    pub episode_number: u32,
    pub watched: bool,
}

/// Payload for marking an entire season watched or unwatched.
#[derive(Debug, Deserialize)]
pub struct SeasonWatchPayload {
    pub show_id: String,
    pub season_number: u32,
    pub watched: bool,
}

/// Payload for marking an entire series watched or unwatched.
#[derive(Debug, Deserialize)]
pub struct SeriesWatchPayload {
    pub show_id: String,
    pub watched: bool,
}

/// Payload for resetting watch progress for a show.
#[derive(Debug, Deserialize)]
pub struct ResetWatchPayload {
    pub show_id: String,
}

/// GET /api/v1/watchlist
/// Returns all entries in the user's watchlist with their progress metrics.
pub async fn get_watchlist_handler(
    State(state): State<WatchlistState>,
) -> Result<Json<Vec<WatchlistEntry>>, (StatusCode, String)> {
    match state.watchlist_store.get_watchlist().await {
        Ok(mut entries) => {
            for entry in &mut entries {
                if let Some(ref mut avail) = entry.availability {
                    avail.episode_status.clear();
                }
            }
            Ok(Json(entries))
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve watchlist: {e}"),
        )),
    }
}

/// POST /api/v1/watchlist/{id}
/// Adds a show to the watchlist.
pub async fn add_to_watchlist_handler(
    State(state): State<WatchlistState>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    if id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }
    match state.watchlist_store.add_to_watchlist(&id).await {
        Ok(()) => {
            if let Some(ref backup) = state.backup_coordinator {
                backup.notify_user_state_changed();
            }
            Ok(StatusCode::OK)
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to add show to watchlist: {e}"),
        )),
    }
}

/// DELETE /api/v1/watchlist/{id}
/// Removes a show from the watchlist.
pub async fn remove_from_watchlist_handler(
    State(state): State<WatchlistState>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    if id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }
    match state.watchlist_store.remove_from_watchlist(&id).await {
        Ok(()) => {
            if let Some(ref backup) = state.backup_coordinator {
                backup.notify_user_state_changed();
            }
            Ok(StatusCode::OK)
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to remove show from watchlist: {e}"),
        )),
    }
}

/// GET /api/v1/shows/{id}/progress
/// Retrieves progress metrics for a specific show.
pub async fn get_show_progress_handler(
    State(state): State<WatchlistState>,
    Path(id): Path<String>,
) -> Result<Json<ShowProgress>, (StatusCode, String)> {
    if id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }
    match state.watchlist_store.get_show_progress(&id).await {
        Ok(Some(progress)) => Ok(Json(progress)),
        Ok(None) => Ok(Json(ShowProgress::default())),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve show progress: {e}"),
        )),
    }
}

/// POST /api/v1/watch/episode
/// Updates episode watch status and returns the recomputed `ShowProgress`.
pub async fn toggle_episode_watch_handler(
    State(state): State<WatchlistState>,
    Json(payload): Json<EpisodeWatchPayload>,
) -> Result<Json<ShowProgress>, (StatusCode, String)> {
    if payload.show_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }

    state
        .watchlist_store
        .set_episode_watched(
            &payload.show_id,
            payload.season_number,
            payload.episode_number,
            payload.watched,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to update episode watch state: {e}"),
            )
        })?;

    if let Some(ref backup) = state.backup_coordinator {
        backup.notify_user_state_changed();
    }

    let progress = state
        .watchlist_store
        .get_show_progress(&payload.show_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve updated progress: {e}"),
            )
        })?
        .unwrap_or_default();

    Ok(Json(progress))
}

/// POST /api/v1/watch/season
/// Updates all episodes in a season to watched/unwatched and returns the recomputed `ShowProgress`.
pub async fn toggle_season_watch_handler(
    State(state): State<WatchlistState>,
    Json(payload): Json<SeasonWatchPayload>,
) -> Result<Json<ShowProgress>, (StatusCode, String)> {
    if payload.show_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }

    state
        .watchlist_store
        .set_season_watched(&payload.show_id, payload.season_number, payload.watched)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to update season watch state: {e}"),
            )
        })?;

    if let Some(ref backup) = state.backup_coordinator {
        backup.notify_user_state_changed();
    }

    let progress = state
        .watchlist_store
        .get_show_progress(&payload.show_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve updated progress: {e}"),
            )
        })?
        .unwrap_or_default();

    Ok(Json(progress))
}

/// POST /api/v1/watch/series
/// Updates all episodes in an entire series to watched/unwatched and returns the recomputed `ShowProgress`.
pub async fn toggle_series_watch_handler(
    State(state): State<WatchlistState>,
    Json(payload): Json<SeriesWatchPayload>,
) -> Result<Json<ShowProgress>, (StatusCode, String)> {
    if payload.show_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }

    state
        .watchlist_store
        .set_series_watched(&payload.show_id, payload.watched)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to update series watch state: {e}"),
            )
        })?;

    if let Some(ref backup) = state.backup_coordinator {
        backup.notify_user_state_changed();
    }

    let progress = state
        .watchlist_store
        .get_show_progress(&payload.show_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve updated progress: {e}"),
            )
        })?
        .unwrap_or_default();

    Ok(Json(progress))
}

/// POST /api/v1/watch/reset
/// Clears watch progress for a show and returns the reset `ShowProgress`.
pub async fn reset_watch_handler(
    State(state): State<WatchlistState>,
    Json(payload): Json<ResetWatchPayload>,
) -> Result<Json<ShowProgress>, (StatusCode, String)> {
    if payload.show_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }

    state
        .watchlist_store
        .reset_show_progress(&payload.show_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to reset watch progress: {e}"),
            )
        })?;

    if let Some(ref backup) = state.backup_coordinator {
        backup.notify_user_state_changed();
    }

    let progress = state
        .watchlist_store
        .get_show_progress(&payload.show_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve reset progress: {e}"),
            )
        })?
        .unwrap_or_default();

    Ok(Json(progress))
}

/// GET /api/v1/shows/{id}/seasons
/// Retrieves all seasons and episodes with watch status for a show.
pub async fn get_show_seasons_handler(
    State(state): State<WatchlistState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<shared::models::SeasonDetail>>, (StatusCode, String)> {
    if id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Show ID cannot be empty".to_string(),
        ));
    }
    match state.watchlist_store.get_show_seasons(&id).await {
        Ok(seasons) => Ok(Json(seasons)),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve seasons: {e}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::models::{
        AvailabilityBadge, DateSource, EngineError, RegionalDate, ShowAvailability, WatchCategory,
    };
    use std::collections::BTreeMap;
    use std::sync::Arc;

    struct StubWatchlistStore(Vec<WatchlistEntry>);

    #[async_trait::async_trait]
    impl engine::traits::WatchlistStore for StubWatchlistStore {
        async fn get_watchlist(&self) -> Result<Vec<WatchlistEntry>, EngineError> {
            Ok(self.0.clone())
        }
        async fn add_to_watchlist(&self, _show_id: &str) -> Result<(), EngineError> {
            Ok(())
        }
        async fn remove_from_watchlist(&self, _show_id: &str) -> Result<(), EngineError> {
            Ok(())
        }
        async fn is_in_watchlist(&self, _show_id: &str) -> Result<bool, EngineError> {
            Ok(false)
        }
        async fn get_show_progress(
            &self,
            _show_id: &str,
        ) -> Result<Option<ShowProgress>, EngineError> {
            Ok(None)
        }
        async fn set_episode_watched(
            &self,
            _show_id: &str,
            _season_number: u32,
            _episode_number: u32,
            _watched: bool,
        ) -> Result<(), EngineError> {
            Ok(())
        }
        async fn set_season_watched(
            &self,
            _show_id: &str,
            _season_number: u32,
            _watched: bool,
        ) -> Result<(), EngineError> {
            Ok(())
        }
        async fn set_series_watched(
            &self,
            _show_id: &str,
            _watched: bool,
        ) -> Result<(), EngineError> {
            Ok(())
        }
        async fn reset_show_progress(&self, _show_id: &str) -> Result<(), EngineError> {
            Ok(())
        }
        async fn get_show_seasons(
            &self,
            _show_id: &str,
        ) -> Result<Vec<shared::models::SeasonDetail>, EngineError> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn get_watchlist_handler_strips_episode_status_while_preserving_summary_fields() {
        let mut episode_status = BTreeMap::new();
        episode_status.insert(
            (1, 1),
            RegionalDate::Confirmed {
                date: "2026-01-01".into(),
                air_time: None,
                network_or_provider: Some("ITVX".into()),
                source: DateSource::UkDomestic,
            },
        );
        let entry = WatchlistEntry {
            show_id: "202".into(),
            title: "Broadchurch".into(),
            poster_url: None,
            provider_ids: vec!["itvx".into()],
            progress: ShowProgress {
                total_episodes: 8,
                watched_episodes: 2,
                percentage: 25.0,
                up_next: None,
                is_completed: false,
            },
            in_watchlist: true,
            status: Some("Ended".into()),
            availability: Some(ShowAvailability {
                show_id: "202".into(),
                category: WatchCategory::AvailableNow { in_progress: true },
                badge: AvailabilityBadge::AvailableNow,
                watch_on: vec!["ITVX".into()],
                episode_status,
                ..Default::default()
            }),
        };

        let store = StubWatchlistStore(vec![entry]);
        let state = WatchlistState {
            watchlist_store: Arc::new(store),
            backup_coordinator: None,
        };

        let Json(entries) = get_watchlist_handler(State(state)).await.unwrap();
        assert_eq!(entries.len(), 1);
        let avail = entries[0].availability.as_ref().unwrap();
        assert!(avail.episode_status.is_empty());
        assert_eq!(avail.watch_on, vec!["ITVX".to_string()]);

        let json = serde_json::to_string(&entries).unwrap();
        assert!(!json.contains("episode_status"));
        assert!(json.contains("AvailableNow"));
        assert!(json.contains("ITVX"));
    }
}
