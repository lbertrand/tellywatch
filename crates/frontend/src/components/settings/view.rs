use super::handlers::{handle_backdrop_click_target, handle_close_click};
use super::tabs::{SettingsTab, SettingsTabsNav};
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
    #[prop(optional)] shows_with_episodes: Option<RwSignal<u64>>,
    #[prop(optional)] on_sync_now: Option<Callback<()>>,
    #[prop(optional)] providers: Option<RwSignal<Vec<ProviderInfo>>>,
    #[prop(optional)] on_provider_toggle: Option<Callback<String>>,
) -> impl IntoView {
    let total_shows = total_shows.unwrap_or_else(|| RwSignal::new(0));
    let last_synced_at = last_synced_at.unwrap_or_else(|| RwSignal::new(None::<String>));
    let sync_outcome = sync_outcome.unwrap_or_else(|| RwSignal::new(None::<String>));
    let is_syncing_signal = is_syncing.unwrap_or_else(|| RwSignal::new(false));
    let sync_error = sync_error.unwrap_or_else(|| RwSignal::new(None::<String>));
    let providers_signal =
        providers.unwrap_or_else(|| RwSignal::new(super::grid::default_uk_providers()));
    let active_tab = RwSignal::new(SettingsTab::Subscriptions);
    let _ = (
        detailed_shows,
        cached_images,
        total_images,
        shows_with_episodes,
    );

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
                    <h2 id="settings-title" class="settings-title">"Settings"</h2>
                    <p class="settings-subtitle">
                        "Manage your UK subscriptions, API keys, schedule feeds, catalog sync, and cloud backups."
                    </p>
                </div>

                <SettingsTabsNav active_tab=active_tab />

                <div
                    class="settings-tab-panel"
                    class:hidden=move || active_tab.get() != SettingsTab::Subscriptions
                    role="tabpanel"
                    data-tab-panel="subscriptions"
                >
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
                </div>

                <div
                    class="settings-tab-panel"
                    class:hidden=move || active_tab.get() != SettingsTab::Apis
                    role="tabpanel"
                    data-tab-panel="apis"
                >
                    <section class="settings-api-card" aria-label="TMDB Configuration">
                        <div class="settings-section-header">
                            <h3 class="settings-section-title">"TMDB Configuration"</h3>
                            <p class="settings-section-subtitle">
                                "TMDB v3 API key for show metadata, search, and UK provider schedules."
                            </p>
                        </div>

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
                                <div class="settings-inline-input-row">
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
                                </div>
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
                        </form>
                    </section>

                    <super::uk_schedule_feeds::UkScheduleFeedsSection />
                </div>

                <div
                    class="settings-tab-panel"
                    class:hidden=move || active_tab.get() != SettingsTab::Catalog
                    role="tabpanel"
                    data-tab-panel="catalog"
                >
                    {super::catalog_status::CatalogStatusCard(super::catalog_status::CatalogStatusCardProps {
                        initial_total_shows: None,
                        initial_last_synced_at: None,
                        initial_outcome: None,
                        is_syncing: Some(is_syncing_signal),
                        total_shows: Some(total_shows),
                        last_synced_at: Some(last_synced_at),
                        sync_outcome: Some(sync_outcome),
                        sync_error: Some(sync_error),
                        on_sync_now,
                    })}
                </div>

                <div
                    class="settings-tab-panel"
                    class:hidden=move || active_tab.get() != SettingsTab::Backup
                    role="tabpanel"
                    data-tab-panel="backup"
                >
                    <super::cloud_backup::CloudBackupSection />
                </div>

                <super::grid::AttributionFooter />
            </div>
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::components::settings::grid;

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
                let providers = RwSignal::new(grid::default_uk_providers());
                let toggled_id = RwSignal::new(String::new());
                let toggle_callback = Callback::new(move |id: String| {
                    toggled_id.set(id.clone());
                    grid::handle_provider_toggle_optimistic(&id, providers);
                });

                let render = || {
                    SettingsModalView(SettingsModalViewProps {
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
                        shows_with_episodes: None,
                        on_sync_now: None,
                        providers: Some(providers),
                        on_provider_toggle: Some(toggle_callback),
                    })
                    .into_view()
                    .to_html()
                };

                let html_normal = render();
                assert!(html_normal.contains("settings-overlay"));
                assert!(html_normal.contains("settings-card"));
                assert!(html_normal.contains("TMDB Configuration"));
                assert!(html_normal.contains("Save Changes"));

                // BDD verification: free-to-air active, paid subscription inactive
                for fta in ["Toggle BBC iPlayer", "Toggle ITVX", "Toggle Channel 4"] {
                    assert!(html_normal.contains(&format!(
                        r#"aria-label="{}" class="provider-switch active""#,
                        fta
                    )));
                }
                for paid in ["Toggle Sky TV", "Toggle Netflix UK", "Toggle Disney+ UK"] {
                    assert!(html_normal
                        .contains(&format!(r#"aria-label="{}" class="provider-switch""#, paid)));
                    assert!(!html_normal.contains(&format!(
                        r#"aria-label="{}" class="provider-switch active""#,
                        paid
                    )));
                }

                // Interactive state dispatching: toggle Netflix
                toggle_callback.run("netflix_uk".to_string());
                assert_eq!(toggled_id.get(), "netflix_uk");
                let html_after_toggle = render();
                assert!(html_after_toggle
                    .contains(r#"aria-label="Toggle Netflix UK" class="provider-switch active""#));

                // Error state
                error_message.set(Some("Invalid API key entered".to_string()));
                let html_error = render();
                assert!(html_error.contains("Invalid API key entered"));

                // Submitting state
                is_submitting.set(true);
                let html_submitting = render();
                assert!(html_submitting.contains("disabled"));
            })
            .await;
    }

    #[tokio::test]
    async fn given_settings_modal_view_mounted_when_inspecting_provider_grid_then_fta_cards_render_enabled_and_paid_disabled(
    ) {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new("test_key".to_string());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);
                let providers = RwSignal::new(grid::default_uk_providers());
                let on_provider_toggle = Callback::new(|_: String| {});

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
                    shows_with_episodes: None,
                    on_sync_now: None,
                    providers: Some(providers),
                    on_provider_toggle: Some(on_provider_toggle),
                })
                .into_view()
                .to_html();

                // Free-to-air cards render enabled
                assert!(html.contains(r#"aria-label="Toggle BBC iPlayer" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle ITVX" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Channel 4" class="provider-switch active""#));

                // Paid subscription cards render disabled
                for paid in [
                    "Toggle Sky TV", "Toggle Netflix UK", "Toggle Disney+ UK",
                    "Toggle Apple TV+", "Toggle Prime Video UK", "Toggle NOW", "Toggle Paramount+",
                ] {
                    assert!(html.contains(&format!(r#"aria-label="{}" class="provider-switch""#, paid)));
                    assert!(!html.contains(&format!(r#"aria-label="{}" class="provider-switch active""#, paid)));
                }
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
                let providers = RwSignal::new(grid::default_uk_providers());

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
                    shows_with_episodes: None,
                    on_sync_now: None,
                    providers: Some(providers),
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-overlay"));
                assert!(html.contains("settings-card"));
                assert!(html.contains("TMDB Configuration"));
                assert!(html.contains("UK Provider Subscriptions"));
            })
            .await;
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod wasm_tests {
    use super::*;
    use crate::components::settings::grid;
    use leptos::wasm_bindgen::JsCast;
    use wasm_bindgen_test::*;

    wasm_bindgen_test_configure!(run_in_browser);

    #[wasm_bindgen_test]
    async fn given_settings_modal_view_mounted_in_dom_then_fta_cards_render_enabled_and_paid_disabled(
    ) {
        let window = leptos::web_sys::window().expect("Window");
        let document = window.document().expect("Document");
        let container = document.create_element("div").expect("div");
        let html_element = container
            .dyn_into::<leptos::web_sys::HtmlElement>()
            .expect("HtmlElement");
        document
            .body()
            .expect("Body")
            .append_child(&html_element)
            .expect("Append");

        let api_key = RwSignal::new("test_key".to_string());
        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);
        let providers = RwSignal::new(grid::default_uk_providers());
        let toggled = RwSignal::new(String::new());
        let on_provider_toggle = Callback::new(move |id: String| {
            toggled.set(id.clone());
            grid::handle_provider_toggle_optimistic(&id, providers);
        });

        let handle = leptos::mount::mount_to(html_element.clone(), move || {
            view! {
                <SettingsModalView
                    api_key=api_key
                    is_submitting=is_submitting
                    error_message=error_message
                    providers=providers
                    on_provider_toggle=on_provider_toggle
                />
            }
        });
        leptos::task::tick().await;

        let bbc = html_element
            .query_selector("button.provider-switch[aria-label=\"Toggle BBC iPlayer\"]")
            .unwrap()
            .unwrap();
        assert!(bbc.class_list().contains("active"));

        let netflix = html_element
            .query_selector("button.provider-switch[aria-label=\"Toggle Netflix UK\"]")
            .unwrap()
            .unwrap();
        assert!(!netflix.class_list().contains("active"));

        let click = leptos::web_sys::MouseEvent::new("click").unwrap();
        netflix.dispatch_event(&click).unwrap();
        leptos::task::tick().await;

        assert_eq!(toggled.get_untracked(), "netflix_uk");
        assert!(netflix.class_list().contains("active"));

        drop(handle);
    }
}
