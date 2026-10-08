use super::handlers::{handle_backdrop_click_target, handle_close_click};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use shared::models::ProviderInfo;

/// Presentational view for the Settings modal that binds reactive signals to DOM elements.
#[component]
pub fn SettingsModalView(
    api_key: RwSignal<String>,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    #[prop(optional)] on_submit: Option<Callback<leptos::web_sys::SubmitEvent>>,
    #[prop(optional)] on_close: Option<Callback<()>>,
    #[prop(optional)] total_shows: Option<RwSignal<u64>>,
    #[prop(optional)] detailed_shows: Option<RwSignal<u64>>,
    #[prop(optional)] last_synced_at: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_outcome: Option<RwSignal<Option<String>>>,
    #[prop(optional)] is_syncing: Option<RwSignal<bool>>,
    #[prop(optional)] sync_error: Option<RwSignal<Option<String>>>,
    #[prop(optional)] cached_images: Option<RwSignal<u64>>,
    #[prop(optional)] total_images: Option<RwSignal<u64>>,
    #[prop(optional)] on_sync_now: Option<Callback<()>>,
    #[prop(optional)] providers: Option<RwSignal<Vec<ProviderInfo>>>,
    #[prop(optional)] on_provider_toggle: Option<Callback<String>>,
) -> impl IntoView {
    let total_shows = total_shows.unwrap_or_else(|| RwSignal::new(0));
    let detailed_shows = detailed_shows.unwrap_or_else(|| RwSignal::new(0));
    let last_synced_at = last_synced_at.unwrap_or_else(|| RwSignal::new(None::<String>));
    let sync_outcome = sync_outcome.unwrap_or_else(|| RwSignal::new(None::<String>));
    let is_syncing_signal = is_syncing.unwrap_or_else(|| RwSignal::new(false));
    let sync_error = sync_error.unwrap_or_else(|| RwSignal::new(None::<String>));
    let cached_images = cached_images.unwrap_or_else(|| RwSignal::new(0));
    let total_images = total_images.unwrap_or_else(|| RwSignal::new(0));
    let providers_signal =
        providers.unwrap_or_else(|| RwSignal::new(super::grid::default_uk_providers()));

    let on_backdrop_click = move |event: leptos::web_sys::MouseEvent| {
        // If the user clicked directly on the overlay backdrop
        if let Some(target) = event.target() {
            if let Ok(element) = target.dyn_into::<leptos::web_sys::HtmlElement>() {
                let has_overlay = element.class_list().contains("settings-overlay");
                let in_card = element.closest(".settings-card").ok().flatten().is_some();
                handle_backdrop_click_target(has_overlay, in_card, on_close);
            }
        }
    };

    view! {
        <div
            class="settings-overlay"
            role="dialog"
            aria-modal="true"
            aria-labelledby="settings-title"
            on:click=on_backdrop_click
        >
            <div
                class="settings-card"
                on:click=move |event: leptos::web_sys::MouseEvent| {
                    event.stop_propagation();
                }
            >
                <div class="settings-header">
                    <div class="settings-header-top">
                        <div class="settings-badge">"SETTINGS"</div>
                        <button
                            type="button"
                            class="settings-close-btn"
                            aria-label="Close Settings"
                            on:click=move |_| handle_close_click(on_close)
                        >
                            "✕"
                        </button>
                    </div>
                    <h2 id="settings-title" class="settings-title">"TMDB Configuration"</h2>
                    <p class="settings-subtitle">
                        "Update your TMDB API Key used for metadata search, cast info, and UK TV schedule tracking."
                    </p>
                </div>

                {super::catalog_status::CatalogStatusCard(super::catalog_status::CatalogStatusCardProps {
                    initial_total_shows: None,
                    initial_detailed_shows: None,
                    initial_last_synced_at: None,
                    initial_outcome: None,
                    initial_cached_images: None,
                    initial_total_images: None,
                    is_syncing: Some(is_syncing_signal),
                    total_shows: Some(total_shows),
                    detailed_shows: Some(detailed_shows),
                    last_synced_at: Some(last_synced_at),
                    sync_outcome: Some(sync_outcome),
                    sync_error: Some(sync_error),
                    cached_images: Some(cached_images),
                    total_images: Some(total_images),
                    on_sync_now,
                })}


                <form
                    class="settings-form"
                    on:submit=move |event| {
                        if let Some(handler) = on_submit {
                            handler.run(event);
                        }
                    }
                >
                    <div class="form-group">
                        <label for="tmdb-settings-key-input" class="form-label">
                            "TMDB API Key"
                        </label>
                        <input
                            id="tmdb-settings-key-input"
                            type="text"
                            class="form-input settings-input"
                            placeholder="Enter your new TMDB API Key (v3 auth)..."
                            autocomplete="off"
                            disabled=move || is_submitting.get()
                            prop:value=move || api_key.get()
                            on:input=move |event| api_key.set(event_target_value(&event))
                        />
                        <span class="form-hint">
                            "Need to generate or find your key? "
                            <a
                                href="https://www.themoviedb.org/settings/api"
                                target="_blank"
                                rel="noopener noreferrer"
                                class="form-link"
                            >
                                "TMDB API Settings"
                            </a>
                            " (persisted to ~/.tellywatch/tellywatch.toml)."
                        </span>
                    </div>

                    <div
                        class="settings-error"
                        class:hidden=move || error_message.get().is_none()
                        role="alert"
                    >
                        <span class="error-icon">"⚠️"</span>
                        <span class="error-text">
                            {move || error_message.get().unwrap_or_default()}
                        </span>
                    </div>

                    <div class="form-actions settings-actions">
                        <button
                            type="button"
                            class="settings-btn settings-btn-secondary"
                            disabled=move || is_submitting.get()
                            on:click=move |_| handle_close_click(on_close)
                        >
                            "Cancel"
                        </button>
                        <button
                            type="submit"
                            class="settings-btn settings-btn-primary"
                            disabled=move || is_submitting.get()
                        >
                            <span class="btn-text" class:hidden=move || is_submitting.get()>
                                "Save Changes"
                            </span>
                            <span class="btn-loading-content" class:hidden=move || !is_submitting.get()>
                                <span class="spinner"></span>
                                "Validating & Saving..."
                            </span>
                        </button>
                    </div>
                </form>

                <div class="settings-subscriptions-section" data-tab="subscriptions" role="region" aria-label="Subscriptions">
                    <div class="settings-section-header">
                        <h3 class="settings-section-title">"UK Provider Subscriptions"</h3>
                        <p class="settings-section-subtitle">
                            "Manage enabled broadcast and streaming providers."
                        </p>
                    </div>
                    <super::grid::ProviderGrid
                        providers=providers_signal
                        on_toggle=Callback::new(move |id: String| {
                            if let Some(cb) = on_provider_toggle {
                                cb.run(id);
                            } else {
                                super::grid::handle_provider_toggle_optimistic(&id, providers_signal);
                            }
                        })
                    />
                </div>

                <super::grid::AttributionFooter />
            </div>
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renders_settings_modal_view_all_states() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new("test_key".to_string());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);
                let closed = RwSignal::new(false);
                let close_callback = Callback::new(move |()| closed.set(true));

                let html_normal = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: Some(close_callback),
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    on_sync_now: None,
                    providers: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                assert!(html_normal.contains("settings-overlay"));
                assert!(html_normal.contains("settings-card"));
                assert!(html_normal.contains("TMDB Configuration"));
                assert!(html_normal.contains("settings-error hidden"));
                assert!(html_normal.contains("Save Changes"));
                assert!(!html_normal.contains("disabled"));

                // Error state
                error_message.set(Some("Invalid API key entered".to_string()));
                let html_error = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: None,
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    on_sync_now: None,
                    providers: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                assert!(html_error.contains("Invalid API key entered"));
                assert!(!html_error.contains("settings-error hidden"));

                // Submitting / loading state
                is_submitting.set(true);
                let html_submitting = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: None,
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    on_sync_now: None,
                    providers: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                assert!(html_submitting.contains("disabled"));
                assert!(
                    html_submitting.contains("Validating &amp; Saving...")
                        || html_submitting.contains("Validating & Saving...")
                );

                // Form with on_submit handler
                let submitted = RwSignal::new(false);
                let submit_callback = Callback::new(move |_| submitted.set(true));
                let html_with_submit = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: Some(submit_callback),
                    on_close: Some(close_callback),
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    on_sync_now: None,
                    providers: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();
                assert!(html_with_submit.contains("settings-form"));
            })
            .await;
    }

    #[tokio::test]
    async fn renders_settings_modal_view_empty_signals() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new(String::new());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let html = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: None,
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    on_sync_now: None,
                    providers: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-overlay"));
                assert!(html.contains("settings-card"));
                assert!(html.contains("TMDB Configuration"));
                assert!(html.contains("SETTINGS"));
                assert!(html.contains("Save Changes"));
                assert!(html.contains("Cancel"));
                assert!(html.contains("settings-close-btn"));
                assert!(html.contains("tmdb-settings-key-input"));
                assert!(html.contains("form-hint"));
                assert!(html.contains("catalog-status-card"));
                assert!(html.contains("UK Provider Subscriptions"));
            })
            .await;
    }
}
