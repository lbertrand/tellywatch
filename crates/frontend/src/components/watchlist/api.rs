//! API and network actions for Watchlist (fetching, reset progress, mark season, removal).

#[cfg(target_arch = "wasm32")]
use gloo_net::http::Request;
use leptos::prelude::*;
#[cfg(target_arch = "wasm32")]
use shared::models::ShowProgress;
use shared::models::WatchlistEntry;

#[cfg(target_arch = "wasm32")]
use super::types::sort_watchlist_entries;
use crate::components::card::WatchlistAction;

/// Dispatches the reset progress callback with the show ID when clicked.
pub fn handle_reset_progress(show_id: &str, on_reset: Option<&Callback<String>>) -> bool {
    if let Some(callback) = on_reset {
        callback.run(show_id.to_string());
        true
    } else {
        false
    }
}

/// Sends a request to clear watch history and reset progress for a show.
#[cfg(target_arch = "wasm32")]
pub async fn request_reset_progress(show_id: &str) -> Result<ShowProgress, String> {
    let payload = serde_json::json!({ "show_id": show_id });
    let response = Request::post("/api/v1/watch/reset")
        .json(&payload)
        .map_err(|e| format!("Serialization error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        response
            .json::<ShowProgress>()
            .await
            .map_err(|e| format!("Failed to parse reset progress: {e}"))
    } else {
        Err(format!(
            "Reset progress failed with status {}",
            response.status()
        ))
    }
}

/// Sends a request to mark an entire season watched for a show.
#[cfg(target_arch = "wasm32")]
pub async fn request_mark_season_watched(
    show_id: &str,
    season_number: u32,
) -> Result<ShowProgress, String> {
    let payload = serde_json::json!({
        "show_id": show_id,
        "season_number": season_number,
        "watched": true,
    });
    let response = Request::post("/api/v1/watch/season")
        .json(&payload)
        .map_err(|e| format!("Serialization error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        response
            .json::<ShowProgress>()
            .await
            .map_err(|e| format!("Failed to parse season progress: {e}"))
    } else {
        Err(format!(
            "Season watch request failed with status {}",
            response.status()
        ))
    }
}

/// Sends a request to remove a show from the user's watchlist.
#[cfg(target_arch = "wasm32")]
pub async fn request_remove_from_watchlist(show_id: &str) -> Result<(), String> {
    let url = format!("/api/v1/watchlist/{show_id}");
    let response = Request::delete(&url)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!(
            "Remove from watchlist failed with status {}",
            response.status()
        ))
    }
}

/// Dispatches watchlist untick removal: filters the show from the signal, invokes optional callbacks,
/// and fires the HTTP DELETE request.
pub fn execute_watchlist_untick(
    entries_signal: RwSignal<Vec<WatchlistEntry>>,
    show_id: &str,
    on_toggle: Option<&Callback<WatchlistAction>>,
) -> bool {
    let before_len = entries_signal.with(|list| list.len());
    let target = show_id.to_string();
    entries_signal.update(|list| {
        list.retain(|entry| entry.show_id != target);
    });
    let after_len = entries_signal.with(|list| list.len());
    let removed = after_len < before_len;

    if removed {
        let action = WatchlistAction::Remove(target.clone());
        if let Some(callback) = on_toggle {
            callback.run(action);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let id_async = target;
            leptos::task::spawn_local(async move {
                let _ = request_remove_from_watchlist(&id_async).await;
            });
        }
    }

    removed
}

/// Fetches the user's watchlist entries from the backend API.
#[cfg(target_arch = "wasm32")]
pub async fn fetch_watchlist() -> Result<Vec<WatchlistEntry>, String> {
    let response = Request::get("/api/v1/watchlist")
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        let mut entries = response
            .json::<Vec<WatchlistEntry>>()
            .await
            .map_err(|e| format!("Failed to parse watchlist: {e}"))?;
        sort_watchlist_entries(&mut entries);
        Ok(entries)
    } else {
        Err(format!(
            "Watchlist request failed with status {}",
            response.status()
        ))
    }
}

/// Non-wasm32 stub for fetching watchlist (Pragmatic Exclusion for headless unit testing).
#[cfg(not(target_arch = "wasm32"))]
pub async fn fetch_watchlist() -> Result<Vec<WatchlistEntry>, String> {
    Ok(Vec::new())
}
