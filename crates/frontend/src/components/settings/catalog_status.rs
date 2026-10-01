use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, SyncResponse};

/// Result of initiating a catalog synchronization request and refreshing status.
#[derive(Debug, Clone)]
pub enum CatalogSyncResult {
    Success(SyncResponse, CatalogStatusResponse),
    Conflict(CatalogStatusResponse),
    Error(String),
}

fn format_num(n: u64) -> String {
    let s = n.to_string();
    if s.len() <= 3 {
        return s;
    }
    let mut result = String::new();
    let len = s.len();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}

/// Formats a total show count with proper pluralization and thousands separators.
pub fn format_catalog_count(count: u64) -> String {
    if count == 1 {
        "1 show".to_string()
    } else {
        format!("{} shows", format_num(count))
    }
}

/// Formats the last synchronized timestamp into human-readable text.
pub fn format_last_synced(timestamp: Option<&str>) -> String {
    match timestamp {
        Some(ts) if !ts.trim().is_empty() => {
            let s = ts.trim();
            if let Some((date, time_part)) = s.split_once('T') {
                let (time_str, tz_label) = time_part
                    .strip_suffix('Z')
                    .or_else(|| time_part.strip_suffix("+00:00"))
                    .map(|st| (st, " UTC"))
                    .unwrap_or((time_part, ""));
                let clean_time = time_str.split('.').next().unwrap_or(time_str);
                format!("{date} {clean_time}{tz_label}")
            } else {
                s.to_string()
            }
        }
        _ => "Never synced".to_string(),
    }
}

/// Formats the catalog synchronization outcome into a CSS class and label string.
pub fn format_sync_outcome_badge(outcome: Option<&str>) -> (&'static str, String) {
    match outcome.map(|s| s.to_lowercase()).as_deref() {
        Some("success" | "synced" | "ok") => ("status-success", "Synced".to_string()),
        Some("partial_failure" | "partial") => ("status-partial", "Partial".to_string()),
        Some("failed" | "failure" | "error") => ("status-failed", "Failed".to_string()),
        _ => ("status-idle", "Idle".to_string()),
    }
}

/// Updates reactive catalog signals from a `CatalogStatusResponse`.
pub fn update_catalog_signals_from_status(
    status: &CatalogStatusResponse,
    total_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    is_syncing: RwSignal<bool>,
) {
    total_shows.set(status.total_shows);
    last_synced_at.set(status.last_synced_at.clone());
    if let Some(meta) = &status.sync_metadata {
        let outcome_str = match meta.outcome {
            shared::models::SyncOutcome::Success => "success".to_string(),
            shared::models::SyncOutcome::PartialFailure(_) => "partial_failure".to_string(),
            shared::models::SyncOutcome::Failed(_) => "failed".to_string(),
        };
        sync_outcome.set(Some(outcome_str));
    }
    is_syncing.set(status.is_syncing);
}

/// Formats the cached images count and total available into ratio and percentage.
pub fn format_images_cached(cached: u64, total: u64) -> String {
    if total == 0 {
        if cached == 0 {
            "0 cached".to_string()
        } else {
            format!("{} cached", format_num(cached))
        }
    } else {
        let pct = ((cached as f64 / total as f64) * 100.0).round() as u64;
        format!("{} / {} ({}%)", format_num(cached), format_num(total), pct)
    }
}

/// Updates reactive catalog signals including image cache counters from a `CatalogStatusResponse`.
pub fn update_catalog_signals_full(
    status: &CatalogStatusResponse,
    total_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    is_syncing: RwSignal<bool>,
    cached_images: RwSignal<u64>,
    total_images: RwSignal<u64>,
) {
    update_catalog_signals_from_status(
        status,
        total_shows,
        last_synced_at,
        sync_outcome,
        is_syncing,
    );
    cached_images.set(status.stats.cached_images);
    total_images.set(status.stats.total_images);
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

#[cfg(target_arch = "wasm32")]
/// Spawns background polling interval on wasm32 until catalog synchronization finishes.
pub fn start_catalog_polling(
    is_syncing: RwSignal<bool>,
    total_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    _sync_error: RwSignal<Option<String>>,
) {
    use leptos::wasm_bindgen::closure::Closure;
    use leptos::wasm_bindgen::JsCast;

    if !is_syncing.get_untracked() {
        return;
    }

    if let Some(window) = leptos::web_sys::window() {
        let interval_id = std::rc::Rc::new(std::cell::Cell::new(None::<i32>));
        let interval_id_clone = interval_id.clone();

        let cb = Closure::wrap(Box::new(move || {
            let interval_id_for_async = interval_id_clone.clone();
            leptos::task::spawn_local(async move {
                let stop = |id_cell: &std::rc::Rc<std::cell::Cell<Option<i32>>>| {
                    if let (Some(id), Some(w)) = (id_cell.get(), leptos::web_sys::window()) {
                        w.clear_interval_with_handle(id);
                    }
                };
                if !is_syncing.get_untracked() {
                    stop(&interval_id_for_async);
                    return;
                }

                let completed = poll_catalog_status_tick(
                    is_syncing,
                    total_shows,
                    last_synced_at,
                    sync_outcome,
                    fetch_catalog_status,
                )
                .await;

                if completed {
                    is_syncing.set(false);
                    stop(&interval_id_for_async);
                }
            });
        }) as Box<dyn FnMut()>);

        if let Ok(id) = window.set_interval_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            2000,
        ) {
            interval_id.set(Some(id));
            cb.forget();
        }
    }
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

/// Catalog status and manual sync trigger card component.
#[component]
pub fn CatalogStatusCard(
    #[prop(optional)] initial_total_shows: Option<u64>,
    #[prop(optional)] initial_last_synced_at: Option<String>,
    #[prop(optional)] initial_outcome: Option<String>,
    #[prop(optional)] initial_cached_images: Option<u64>,
    #[prop(optional)] initial_total_images: Option<u64>,
    #[prop(optional)] is_syncing: Option<RwSignal<bool>>,
    #[prop(optional)] total_shows: Option<RwSignal<u64>>,
    #[prop(optional)] last_synced_at: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_outcome: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_error: Option<RwSignal<Option<String>>>,
    #[prop(optional)] cached_images: Option<RwSignal<u64>>,
    #[prop(optional)] total_images: Option<RwSignal<u64>>,
    #[prop(optional)] on_sync_now: Option<Callback<()>>,
) -> impl IntoView {
    let is_syncing = is_syncing.unwrap_or_else(|| RwSignal::new(false));
    let total_shows =
        total_shows.unwrap_or_else(|| RwSignal::new(initial_total_shows.unwrap_or(0)));
    let last_synced_at = last_synced_at.unwrap_or_else(|| RwSignal::new(initial_last_synced_at));
    let sync_outcome = sync_outcome.unwrap_or_else(|| RwSignal::new(initial_outcome));
    let sync_error = sync_error.unwrap_or_else(|| RwSignal::new(None::<String>));
    let cached_images =
        cached_images.unwrap_or_else(|| RwSignal::new(initial_cached_images.unwrap_or(0)));
    let total_images =
        total_images.unwrap_or_else(|| RwSignal::new(initial_total_images.unwrap_or(0)));

    #[cfg(target_arch = "wasm32")]
    {
        leptos::task::spawn_local(async move {
            if let Ok(status) = fetch_catalog_status().await {
                update_catalog_signals_full(
                    &status,
                    total_shows,
                    last_synced_at,
                    sync_outcome,
                    is_syncing,
                    cached_images,
                    total_images,
                );
                if status.is_syncing {
                    start_catalog_polling(
                        is_syncing,
                        total_shows,
                        last_synced_at,
                        sync_outcome,
                        sync_error,
                    );
                }
            }
        });
    }

    let handle_sync_click = move |_| {
        handle_sync_click_action(
            on_sync_now,
            is_syncing,
            total_shows,
            last_synced_at,
            sync_outcome,
            sync_error,
        );
    };

    view! {
        <div class="catalog-status-card" aria-label="Catalog Synchronization Status">
            <div class="catalog-status-header">
                <div class="catalog-status-info">
                    <h3 class="catalog-status-title">"Catalog Status"</h3>
                    <p class="catalog-status-subtitle">
                        "Local UK television catalog index and automatic synchronization status."
                    </p>
                </div>
                <div class="catalog-status-actions">
                    <button
                        type="button"
                        class="btn-sync-now"
                        disabled=move || is_syncing.get()
                        on:click=handle_sync_click
                    >
                        {move || {
                            if is_syncing.get() {
                                view! { <span class="sync-loading"><span class="spinner" />"Syncing..."</span> }.into_any()
                            } else {
                                view! { <span class="sync-idle">"Sync Now"</span> }.into_any()
                            }
                        }}
                    </button>
                </div>
            </div>

            <div class="catalog-status-stats">
                <div class="catalog-stat-item">
                    <span class="stat-label">"Indexed Shows"</span>
                    <span class="stat-value catalog-stat-count">
                        {move || format_catalog_count(total_shows.get())}
                    </span>
                </div>
                <div class="catalog-stat-item">
                    <span class="stat-label">"Images Cached"</span>
                    <span class="stat-value catalog-stat-cached-images">
                        {move || format_images_cached(cached_images.get(), total_images.get())}
                    </span>
                </div>
                <div class="catalog-stat-item">
                    <span class="stat-label">"Last Synced"</span>
                    <span class="stat-value catalog-stat-last-synced">
                        {move || format_last_synced(last_synced_at.get().as_deref())}
                    </span>
                </div>
                <div class="catalog-stat-item">
                    <span class="stat-label">"Sync State"</span>
                    <span class="stat-value">
                        {move || {
                            let (badge_cls, label) = format_sync_outcome_badge(sync_outcome.get().as_deref());
                            view! { <span class=format!("catalog-sync-badge {badge_cls}")>{label}</span> }
                        }}
                    </span>
                </div>
            </div>

            {move || {
                if let Some(err) = sync_error.get() {
                    view! {
                        <div class="catalog-sync-error" role="alert">
                            <span class="error-icon">"⚠️"</span>
                            <span class="error-text">{err}</span>
                        </div>
                    }.into_any()
                } else {
                    view! { <span class="sync-error-none" /> }.into_any()
                }
            }}
        </div>
    }
}
