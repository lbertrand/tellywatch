use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use shared::models::{IgnoreShowRequest, IgnoredShowEntry};

pub use crate::state::IgnoredShowState;

/// `GET /api/v1/ignored`
/// Returns all user-ignored shows ordered alphabetically by title.
pub async fn get_ignored_shows_handler(
    State(state): State<IgnoredShowState>,
) -> Result<Json<Vec<IgnoredShowEntry>>, (StatusCode, String)> {
    match state.ignored_show_store.get_ignored_shows().await {
        Ok(items) => Ok(Json(items)),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve ignored shows: {e}"),
        )),
    }
}

/// `POST /api/v1/ignored`
/// Adds or updates an ignored show by `show_id` and/or `title`.
pub async fn add_ignored_show_handler(
    State(state): State<IgnoredShowState>,
    Json(payload): Json<IgnoreShowRequest>,
) -> Result<Json<IgnoredShowEntry>, (StatusCode, String)> {
    let has_sid = payload
        .show_id
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_title = !payload.title.trim().is_empty();
    if !has_sid && !has_title {
        return Err((
            StatusCode::BAD_REQUEST,
            "Ignored show requires a non-empty title or show_id".to_string(),
        ));
    }

    match state
        .ignored_show_store
        .add_ignored_show(
            payload.show_id.as_deref(),
            &payload.title,
            payload.poster_url.as_deref(),
        )
        .await
    {
        Ok(entry) => {
            if let Some(ref backup) = state.backup_coordinator {
                backup.notify_user_state_changed();
            }
            Ok(Json(entry))
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to add ignored show: {e}"),
        )),
    }
}

/// `DELETE /api/v1/ignored/{id}`
/// Removes an ignored show by row ID.
pub async fn remove_ignored_show_handler(
    State(state): State<IgnoredShowState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    match state.ignored_show_store.remove_ignored_show(id).await {
        Ok(true) => {
            if let Some(ref backup) = state.backup_coordinator {
                backup.notify_user_state_changed();
            }
            Ok(StatusCode::OK)
        }
        Ok(false) => Err((
            StatusCode::NOT_FOUND,
            format!("Ignored show {id} not found"),
        )),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to remove ignored show: {e}"),
        )),
    }
}

/// `POST /api/v1/ignored/remove`
/// Removes ignored show rows matching `show_id` and/or `title`.
pub async fn remove_ignored_show_by_key_handler(
    State(state): State<IgnoredShowState>,
    Json(payload): Json<IgnoreShowRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let has_sid = payload
        .show_id
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_title = !payload.title.trim().is_empty();
    if !has_sid && !has_title {
        return Err((
            StatusCode::BAD_REQUEST,
            "Removing an ignored show requires a non-empty title or show_id".to_string(),
        ));
    }

    match state
        .ignored_show_store
        .remove_ignored_show_by_key(payload.show_id.as_deref(), Some(&payload.title))
        .await
    {
        Ok(removed) => {
            if removed > 0 {
                if let Some(ref backup) = state.backup_coordinator {
                    backup.notify_user_state_changed();
                }
            }
            Ok(Json(serde_json::json!({ "removed": removed })))
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to remove ignored show: {e}"),
        )),
    }
}
