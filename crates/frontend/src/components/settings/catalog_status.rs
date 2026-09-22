use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, SyncResponse};

/// Result of initiating a catalog synchronization request and refreshing status.
#[derive(Debug, Clone)]
pub enum CatalogSyncResult {
    Success(SyncResponse, CatalogStatusResponse),
    Error(String),
}

/// Formats a total show count with proper pluralization and thousands separators.
pub fn format_catalog_count(count: u64) -> String {
    if count == 1 {
        "1 show".to_string()
    } else if count < 1000 {
        format!("{count} shows")
    } else {
        let s = count.to_string();
        let mut result = String::new();
        let len = s.len();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (len - i) % 3 == 0 {
                result.push(',');
            }
            result.push(c);
        }
        format!("{result} shows")
    }
}

/// Formats the last synchronized timestamp into human-readable text.
pub fn format_last_synced(timestamp: Option<&str>) -> String {
    match timestamp {
        Some(ts) if !ts.trim().is_empty() => {
            let s = ts.trim();
            if let Some((date, time_part)) = s.split_once('T') {
                let (time_str, tz_label) = if let Some(stripped) = time_part.strip_suffix('Z') {
                    (stripped, " UTC")
                } else if let Some(stripped) = time_part.strip_suffix("+00:00") {
                    (stripped, " UTC")
                } else {
                    (time_part, "")
                };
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
        Some("success") | Some("synced") | Some("ok") => ("status-success", "Synced".to_string()),
        Some("partial_failure") | Some("partial") => ("status-partial", "Partial".to_string()),
        Some("failed") | Some("failure") | Some("error") => ("status-failed", "Failed".to_string()),
        _ => ("status-idle", "Idle".to_string()),
    }
}

/// Sends a catalog synchronization request and retrieves updated catalog status.
pub async fn send_catalog_sync_request() -> CatalogSyncResult {
    let sync_req = match Request::post("/api/v1/catalog/sync?force=true")
        .send()
        .await
    {
        Ok(res) if res.ok() => match res.json::<SyncResponse>().await {
            Ok(data) => data,
            Err(e) => return CatalogSyncResult::Error(format!("JSON decode error: {e}")),
        },
        Ok(res) => {
            return CatalogSyncResult::Error(format!("HTTP error {}", res.status()));
        }
        Err(e) => return CatalogSyncResult::Error(e.to_string()),
    };

    let status_req = match Request::get("/api/v1/catalog/status").send().await {
        Ok(res) if res.ok() => match res.json::<CatalogStatusResponse>().await {
            Ok(data) => data,
            Err(e) => return CatalogSyncResult::Error(format!("JSON decode error: {e}")),
        },
        Ok(res) => {
            return CatalogSyncResult::Error(format!("HTTP error {}", res.status()));
        }
        Err(e) => return CatalogSyncResult::Error(e.to_string()),
    };

    CatalogSyncResult::Success(sync_req, status_req)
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
    is_syncing.set(false);

    match result {
        CatalogSyncResult::Success(sync_res, status_res) => {
            total_shows.set(status_res.total_shows);
            last_synced_at.set(status_res.last_synced_at);
            let outcome_str = match sync_res.outcome {
                shared::models::SyncOutcome::Success => "success".to_string(),
                shared::models::SyncOutcome::PartialFailure(_) => "partial_failure".to_string(),
                shared::models::SyncOutcome::Failed(_) => "failed".to_string(),
            };
            sync_outcome.set(Some(outcome_str));
            sync_error.set(None);
            true
        }
        CatalogSyncResult::Error(err_msg) => {
            sync_error.set(Some(format!("Failed to synchronize catalog: {err_msg}")));
            false
        }
    }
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
            execute_catalog_sync(
                is_syncing,
                total_shows,
                last_synced_at,
                sync_outcome,
                sync_error,
                send_catalog_sync_request,
            )
            .await;
        });
    }
}

/// Catalog status and manual sync trigger card component.
#[component]
pub fn CatalogStatusCard(
    #[prop(optional)] initial_total_shows: Option<u64>,
    #[prop(optional)] initial_last_synced_at: Option<String>,
    #[prop(optional)] initial_outcome: Option<String>,
    #[prop(optional)] is_syncing: Option<RwSignal<bool>>,
    #[prop(optional)] total_shows: Option<RwSignal<u64>>,
    #[prop(optional)] last_synced_at: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_outcome: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_error: Option<RwSignal<Option<String>>>,
    #[prop(optional)] on_sync_now: Option<Callback<()>>,
) -> impl IntoView {
    let is_syncing = is_syncing.unwrap_or_else(|| RwSignal::new(false));
    let total_shows =
        total_shows.unwrap_or_else(|| RwSignal::new(initial_total_shows.unwrap_or(0)));
    let last_synced_at = last_synced_at.unwrap_or_else(|| RwSignal::new(initial_last_synced_at));
    let sync_outcome = sync_outcome.unwrap_or_else(|| RwSignal::new(initial_outcome));
    let sync_error = sync_error.unwrap_or_else(|| RwSignal::new(None::<String>));

    #[cfg(target_arch = "wasm32")]
    {
        leptos::task::spawn_local(async move {
            if let Ok(res) = Request::get("/api/v1/catalog/status").send().await {
                if res.ok() {
                    if let Ok(status) = res.json::<CatalogStatusResponse>().await {
                        total_shows.set(status.total_shows);
                        last_synced_at.set(status.last_synced_at);
                        if let Some(meta) = status.sync_metadata {
                            let outcome_str = match meta.outcome {
                                shared::models::SyncOutcome::Success => "success".to_string(),
                                shared::models::SyncOutcome::PartialFailure(_) => {
                                    "partial_failure".to_string()
                                }
                                shared::models::SyncOutcome::Failed(_) => "failed".to_string(),
                            };
                            sync_outcome.set(Some(outcome_str));
                        }
                    }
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
                                view! {
                                    <span class="sync-loading">
                                        <span class="spinner" />
                                        "Syncing..."
                                    </span>
                                }.into_any()
                            } else {
                                view! {
                                    <span class="sync-idle">"Sync Now"</span>
                                }.into_any()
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
                            view! {
                                <span class=format!("catalog-sync-badge {badge_cls}")>
                                    {label}
                                </span>
                            }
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
