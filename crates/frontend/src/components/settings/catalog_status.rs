use leptos::prelude::*;
use shared::models::CatalogStatusResponse;

pub use super::catalog_status_format::*;
pub use super::catalog_status_ops::*;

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

/// Updates reactive catalog signals including metadata, image cache, and episode counters from a `CatalogStatusResponse`.
#[allow(clippy::too_many_arguments)]
pub fn update_catalog_signals_full(
    status: &CatalogStatusResponse,
    total_shows: RwSignal<u64>,
    detailed_shows: RwSignal<u64>,
    last_synced_at: RwSignal<Option<String>>,
    sync_outcome: RwSignal<Option<String>>,
    is_syncing: RwSignal<bool>,
    cached_images: RwSignal<u64>,
    total_images: RwSignal<u64>,
    shows_with_episodes: RwSignal<u64>,
) {
    update_catalog_signals_from_status(
        status,
        total_shows,
        last_synced_at,
        sync_outcome,
        is_syncing,
    );
    if status.stats.detailed_shows > 0 || detailed_shows.get_untracked() == 0 {
        detailed_shows.set(status.stats.detailed_shows);
    }
    if status.stats.cached_images > 0 || cached_images.get_untracked() == 0 {
        cached_images.set(status.stats.cached_images);
    }
    if status.stats.total_images > 0 || total_images.get_untracked() == 0 {
        total_images.set(status.stats.total_images);
    }
    if status.stats.shows_with_episodes > 0 || shows_with_episodes.get_untracked() == 0 {
        shows_with_episodes.set(status.stats.shows_with_episodes);
    }
}

/// Catalog status and manual sync trigger card component.
#[component]
pub fn CatalogStatusCard(
    #[prop(optional)] initial_total_shows: Option<u64>,
    #[prop(optional)] initial_detailed_shows: Option<u64>,
    #[prop(optional)] initial_last_synced_at: Option<String>,
    #[prop(optional)] initial_outcome: Option<String>,
    #[prop(optional)] initial_cached_images: Option<u64>,
    #[prop(optional)] initial_total_images: Option<u64>,
    #[prop(optional)] initial_shows_with_episodes: Option<u64>,
    #[prop(optional)] is_syncing: Option<RwSignal<bool>>,
    #[prop(optional)] total_shows: Option<RwSignal<u64>>,
    #[prop(optional)] detailed_shows: Option<RwSignal<u64>>,
    #[prop(optional)] last_synced_at: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_outcome: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_error: Option<RwSignal<Option<String>>>,
    #[prop(optional)] cached_images: Option<RwSignal<u64>>,
    #[prop(optional)] total_images: Option<RwSignal<u64>>,
    #[prop(optional)] shows_with_episodes: Option<RwSignal<u64>>,
    #[prop(optional)] on_sync_now: Option<Callback<()>>,
) -> impl IntoView {
    let is_syncing = is_syncing.unwrap_or_else(|| RwSignal::new(false));
    let total_shows =
        total_shows.unwrap_or_else(|| RwSignal::new(initial_total_shows.unwrap_or(0)));
    let detailed_shows =
        detailed_shows.unwrap_or_else(|| RwSignal::new(initial_detailed_shows.unwrap_or(0)));
    let last_synced_at = last_synced_at.unwrap_or_else(|| RwSignal::new(initial_last_synced_at));
    let sync_outcome = sync_outcome.unwrap_or_else(|| RwSignal::new(initial_outcome));
    let sync_error = sync_error.unwrap_or_else(|| RwSignal::new(None::<String>));
    let cached_images =
        cached_images.unwrap_or_else(|| RwSignal::new(initial_cached_images.unwrap_or(0)));
    let total_images =
        total_images.unwrap_or_else(|| RwSignal::new(initial_total_images.unwrap_or(0)));
    let shows_with_episodes = shows_with_episodes
        .unwrap_or_else(|| RwSignal::new(initial_shows_with_episodes.unwrap_or(0)));

    #[cfg(target_arch = "wasm32")]
    {
        let fetch_fn = move || {
            leptos::task::spawn_local(async move {
                if let Ok(status) = fetch_catalog_status().await {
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
                }
            });
        };
        fetch_fn();
        let handle = leptos::prelude::set_interval_with_handle(
            move || fetch_fn(),
            std::time::Duration::from_millis(2500),
        );
        on_cleanup(move || {
            if let Ok(h) = handle {
                h.clear();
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

            <div class="catalog-progress-section">
                <div class="catalog-progress-header">
                    <span class="progress-title">"Catalog Completion"</span>
                    <span class="progress-percentage">
                        {move || {
                            let pct = calculate_catalog_completion_percentage(detailed_shows.get(), total_shows.get());
                            format!("{:.0}%", pct)
                        }}
                    </span>
                </div>
                <div
                    class="catalog-progress-bar single-progress-bar"
                    role="progressbar"
                    aria-valuenow=move || calculate_catalog_completion_percentage(detailed_shows.get(), total_shows.get())
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-label="Overall catalog completion progress"
                >
                    <div
                        class="catalog-progress-fill progress-fill"
                        style=move || {
                            let pct = calculate_catalog_completion_percentage(detailed_shows.get(), total_shows.get());
                            format!("width: {:.1}%;", pct)
                        }
                    />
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
                    <span class="stat-label">"Metadata Enriched"</span>
                    <span class="stat-value catalog-stat-metadata">
                        {move || format_metadata_progress(detailed_shows.get(), total_shows.get())}
                    </span>
                </div>
                <div class="catalog-stat-item">
                    <span class="stat-label">"Images Cached"</span>
                    <span class="stat-value catalog-stat-cached-images">
                        {move || format_images_cached(cached_images.get(), total_images.get())}
                    </span>
                </div>
                <div class="catalog-stat-item">
                    <span class="stat-label">"Episodes & Seasons"</span>
                    <span class="stat-value catalog-stat-episodes">
                        {move || format_episodes_progress(shows_with_episodes.get(), total_shows.get())}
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
