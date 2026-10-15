use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, SyncResponse};

use super::catalog_status::{update_catalog_signals_from_status, update_catalog_signals_full};

/// Result of initiating a catalog synchronization request and refreshing status.
#[derive(Debug, Clone)]
pub enum CatalogSyncResult {
    Success(SyncResponse, CatalogStatusResponse),
    Conflict(CatalogStatusResponse),
    Error(String),
}

/// Fetches the latest catalog synchronization status from `/api/v1/catalog/status`.
pub async fn fetch_catalog_status() -> Result<CatalogStatusResponse, String> {
    match Request::get("/api/v1/catalog/status").send().await {
        Ok(res) if res.ok() => match res.json::<CatalogStatusResponse>().await {
            Ok(data) => Ok(data),
            Err(e) => Err(format!("JSON decode error: {e}")),
        },
        Ok(res) => Err(format!("HTTP error {}", res.status())),
        Err(e) => Err(e.to_string()),
    }
}

/// Sends a catalog synchronization request and retrieves updated catalog status.
/// Gracefully handles HTTP 409 Conflict when another background synchronization is already running.
pub async fn send_catalog_sync_request() -> CatalogSyncResult {
    let sync_req_res = match Request::post("/api/v1/catalog/sync?force=true")
        .send()
        .await
    {
        Ok(res) if res.ok() => match res.json::<SyncResponse>().await {
            Ok(data) => Ok(data),
            Err(e) => return CatalogSyncResult::Error(format!("JSON decode error: {e}")),
        },
        Ok(res) if res.status() == 409 => Err(409),
        Ok(res) => return CatalogSyncResult::Error(format!("HTTP error {}", res.status())),
        Err(e) => return CatalogSyncResult::Error(e.to_string()),
    };

    let status_req = match fetch_catalog_status().await {
        Ok(data) => data,
        Err(e) => return CatalogSyncResult::Error(e),
    };

    match sync_req_res {
        Ok(sync_data) => CatalogSyncResult::Success(sync_data, status_req),
        Err(409) => CatalogSyncResult::Conflict(status_req),
        Err(_) => unreachable!(),
    }
}

/// Core catalog sync executor managing reactive signal transitions.
pub async fn execute_catalog_sync<F, Fut>(
    is_syncing: RwSignal<bool>,
    total_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    sync_error: RwSignal<Option<String>>,
    sync_fn: F,
) -> bool
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = CatalogSyncResult>,
{
    is_syncing.set(true);
    sync_error.set(None);

    let result = sync_fn().await;

    match result {
        CatalogSyncResult::Success(sync_res, status_res) => {
            update_catalog_signals_from_status(
                &status_res,
                total_shows,
                last_synced_at,
                sync_outcome,
                is_syncing,
            );
            let outcome_str = match sync_res.outcome {
                shared::models::SyncOutcome::Success => "success".to_string(),
                shared::models::SyncOutcome::PartialFailure(_) => "partial_failure".to_string(),
                shared::models::SyncOutcome::Failed(_) => "failed".to_string(),
            };
            sync_outcome.set(Some(outcome_str));
            sync_error.set(None);
            true
        }
        CatalogSyncResult::Conflict(status_res) => {
            // A synchronization is already in progress; preserve is_syncing=true without displaying an error alert
            update_catalog_signals_from_status(
                &status_res,
                total_shows,
                last_synced_at,
                sync_outcome,
                is_syncing,
            );
            is_syncing.set(true);
            sync_error.set(None);
            true
        }
        CatalogSyncResult::Error(err_msg) => {
            is_syncing.set(false);
            sync_error.set(Some(format!("Failed to synchronize catalog: {err_msg}")));
            false
        }
    }
}

/// Executes one polling tick for catalog status, updating signals and returning true if synchronization has completed.
pub async fn poll_catalog_status_tick<F, Fut>(
    is_syncing: RwSignal<bool>,
    total_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    fetch_status: F,
) -> bool
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<CatalogStatusResponse, String>>,
{
    if let Ok(status) = fetch_status().await {
        update_catalog_signals_from_status(
            &status,
            total_shows,
            last_synced_at,
            sync_outcome,
            is_syncing,
        );
        !status.is_syncing
    } else {
        false
    }
}

/// Executes one polling tick for catalog status, updating all signals including metadata and image cache counters.
#[allow(clippy::too_many_arguments)]
pub async fn poll_catalog_status_tick_full<F, Fut>(
    is_syncing: RwSignal<bool>,
    total_shows: RwSignal<u64>,
    detailed_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    cached_images: RwSignal<u64>,
    total_images: RwSignal<u64>,
    shows_with_episodes: RwSignal<u64>,
    fetch_status: F,
) -> bool
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<CatalogStatusResponse, String>>,
{
    if let Ok(status) = fetch_status().await {
        update_catalog_signals_full(
            &status,
            total_shows,
            detailed_shows,
            last_synced_at,
            sync_outcome,
            is_syncing,
            cached_images,
            total_images,
            shows_with_episodes,
        );
        !status.is_syncing
    } else {
        false
    }
}

#[cfg(target_arch = "wasm32")]
/// Spawns background polling interval on wasm32 until catalog synchronization finishes, updating all stats signals.
#[allow(clippy::too_many_arguments)]
pub fn start_catalog_polling_full(
    is_syncing: RwSignal<bool>,
    total_shows: RwSignal<u64>,
    detailed_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    cached_images: RwSignal<u64>,
    total_images: RwSignal<u64>,
    shows_with_episodes: RwSignal<u64>,
    _sync_error: RwSignal<Option<String>>,
) {
    if !is_syncing.get_untracked() {
        return;
    }
    let _ = leptos::prelude::set_interval_with_handle(
        move || {
            leptos::task::spawn_local(async move {
                if !is_syncing.get_untracked() {
                    return;
                }
                let done = poll_catalog_status_tick_full(
                    is_syncing,
                    total_shows,
                    detailed_shows,
                    last_synced_at,
                    sync_outcome,
                    cached_images,
                    total_images,
                    shows_with_episodes,
                    fetch_catalog_status,
                )
                .await;
                if done {
                    is_syncing.set(false);
                }
            });
        },
        std::time::Duration::from_millis(2000),
    );
}

#[cfg(not(target_arch = "wasm32"))]
/// Non-wasm32 stub for start_catalog_polling_full.
#[allow(clippy::too_many_arguments)]
pub fn start_catalog_polling_full(
    _is_syncing: RwSignal<bool>,
    _total_shows: RwSignal<u64>,
    _detailed_shows: RwSignal<u64>,
    _last_synced_at: RwSignal<Option<String>>,
    _sync_outcome: RwSignal<Option<String>>,
    _cached_images: RwSignal<u64>,
    _total_images: RwSignal<u64>,
    _shows_with_episodes: RwSignal<u64>,
    _sync_error: RwSignal<Option<String>>,
) {
}

#[cfg(target_arch = "wasm32")]
/// Spawns background polling interval on wasm32 until catalog synchronization finishes.
pub fn start_catalog_polling(
    is_syncing: RwSignal<bool>,
    total_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    _sync_error: RwSignal<Option<String>>,
) {
    if !is_syncing.get_untracked() {
        return;
    }
    let _ = leptos::prelude::set_interval_with_handle(
        move || {
            leptos::task::spawn_local(async move {
                if !is_syncing.get_untracked() {
                    return;
                }
                let done = poll_catalog_status_tick(
                    is_syncing,
                    total_shows,
                    last_synced_at,
                    sync_outcome,
                    fetch_catalog_status,
                )
                .await;
                if done {
                    is_syncing.set(false);
                }
            });
        },
        std::time::Duration::from_millis(2000),
    );
}

#[cfg(not(target_arch = "wasm32"))]
/// Non-wasm32 stub for start_catalog_polling.
pub fn start_catalog_polling(
    _is_syncing: RwSignal<bool>,
    _total_shows: RwSignal<u64>,
    _last_synced_at: RwSignal<Option<String>>,
    _sync_outcome: RwSignal<Option<String>>,
    _sync_error: RwSignal<Option<String>>,
) {
}

/// Handles the Sync Now action click event, invoking custom callback if provided or executing catalog sync.
pub fn handle_sync_click_action(
    on_sync_now: Option<Callback<()>>,
    is_syncing: RwSignal<bool>,
    total_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    sync_error: RwSignal<Option<String>>,
) {
    if let Some(cb) = on_sync_now {
        cb.run(());
    } else {
        leptos::task::spawn_local(async move {
            let ok = execute_catalog_sync(
                is_syncing,
                total_shows,
                last_synced_at,
                sync_outcome,
                sync_error,
                send_catalog_sync_request,
            )
            .await;
            if ok && is_syncing.get() {
                start_catalog_polling(
                    is_syncing,
                    total_shows,
                    last_synced_at,
                    sync_outcome,
                    sync_error,
                );
            }
        });
    }
}
