use leptos::prelude::*;
use shared::models::ProviderInfo;

/// Returns the 15 canonical UK providers with default enabled state and display priority < 50.
pub fn default_uk_providers() -> Vec<ProviderInfo> {
    [
        ("bbc_iplayer", "BBC iPlayer", "free_to_air", true, 1),
        ("itvx", "ITVX", "free_to_air", true, 2),
        ("channel4", "Channel 4", "free_to_air", true, 3),
        ("channel5", "Channel 5", "free_to_air", true, 11),
        ("uktv_play", "UKTV Play", "free_to_air", true, 13),
        ("sky_tv", "Sky TV", "subscription", false, 4),
        ("netflix_uk", "Netflix UK", "subscription", false, 5),
        ("disney_plus_uk", "Disney+ UK", "subscription", false, 6),
        ("apple_tv_plus", "Apple TV+", "subscription", false, 7),
        ("prime_video_uk", "Prime Video UK", "subscription", false, 8),
        ("now_tv", "NOW", "subscription", false, 9),
        ("paramount_plus", "Paramount+", "subscription", false, 10),
        ("hbo_max", "HBO Max", "subscription", false, 12),
        ("discovery_plus", "Discovery+", "subscription", false, 14),
        ("mgm_plus", "MGM+", "subscription", false, 15),
    ]
    .into_iter()
    .map(|(id, name, ptype, enabled, prio)| ProviderInfo {
        id: id.into(),
        name: name.into(),
        provider_type: ptype.into(),
        is_enabled: enabled,
        icon_slug: Some(id.into()),
        display_priority: prio,
    })
    .collect()
}

/// Optimistically toggles a provider's active state in memory (<16ms) and returns previous snapshot.
pub fn handle_provider_toggle_optimistic(
    provider_id: &str,
    providers: RwSignal<Vec<ProviderInfo>>,
) -> Vec<ProviderInfo> {
    let previous = providers.get_untracked();
    providers.update(|list| {
        if let Some(provider) = list.iter_mut().find(|p| p.id == provider_id) {
            provider.is_enabled = !provider.is_enabled;
        }
    });
    previous
}

/// Rolls back provider state to previous snapshot and records error message for toast notification.
pub fn handle_provider_toggle_rollback(
    providers: RwSignal<Vec<ProviderInfo>>,
    error_message: RwSignal<Option<String>>,
    previous_state: Vec<ProviderInfo>,
    error_text: &str,
) {
    providers.set(previous_state);
    error_message.set(Some(error_text.to_string()));
}

/// Curated tiered provider grid component with primary UK canonical services and niche search filter.
#[component]
pub fn ProviderGrid(
    #[prop(into)] providers: Signal<Vec<ProviderInfo>>,
    on_toggle: Callback<String>,
    #[prop(optional, into)] error_message: Option<Signal<Option<String>>>,
) -> impl IntoView {
    let search_query = RwSignal::new(String::new());
    let is_niche_expanded = RwSignal::new(false);

    view! {
        <div class="provider-grid-wrapper">
            {move || {
                if let Some(err_sig) = error_message {
                    if let Some(msg) = err_sig.get() {
                        view! {
                            <div class="settings-error-toast" role="alert">
                                <span class="toast-icon">"⚠️"</span>
                                <span class="toast-text">{msg}</span>
                            </div>
                        }.into_any()
                    } else {
                        view! { <span class="toast-none" /> }.into_any()
                    }
                } else {
                    view! { <span class="toast-none" /> }.into_any()
                }
            }}

            <div class="niche-controls">
                <input
                    type="search"
                    class="provider-search-input"
                    placeholder="Search providers..."
                    prop:value=move || search_query.get()
                    on:input=move |event| search_query.set(event_target_value(&event))
                />
                <button
                    type="button"
                    class="btn-toggle-niche"
                    on:click=move |_| is_niche_expanded.update(|open| *open = !*open)
                >
                    {move || if is_niche_expanded.get() { "Hide Niche Providers ▲" } else { "Show Niche Providers ▼" }}
                </button>
            </div>

            {move || {
                let all_list = providers.get();
                let query = search_query.get().trim().to_lowercase();

                let clean_candidates: Vec<ProviderInfo> = all_list
                    .into_iter()
                    .filter(|p| p.is_curated_uk() || !p.is_flavour_or_channel_variant())
                    .collect();

                let mut grouped: Vec<ProviderInfo> = Vec::new();
                for mut provider in clean_candidates {
                    provider.name = provider.clean_title();
                    if let Some(existing) = grouped
                        .iter_mut()
                        .find(|p| p.name == provider.name || p.id == provider.id)
                    {
                        existing.is_enabled = existing.is_enabled || provider.is_enabled;
                        existing.display_priority =
                            existing.display_priority.min(provider.display_priority);
                    } else {
                        grouped.push(provider);
                    }
                }

                if grouped.is_empty() {
                    view! {
                        <div class="provider-toggle-grid provider-empty-grid" aria-label="UK Provider Subscriptions">
                            <div class="provider-empty-state">
                                <p class="empty-title">"No Providers Configured"</p>
                                <p class="empty-desc">"No UK broadcast or streaming providers are currently configured."</p>
                            </div>
                        </div>
                    }.into_any()
                } else {
                    let is_primary = |p: &ProviderInfo| p.is_curated_uk();

                    let mut fta: Vec<ProviderInfo> = grouped
                        .iter()
                        .filter(|p| {
                            is_primary(p) && shared::models::is_uk_free_to_air_provider(&p.id)
                        })
                        .filter(|p| query.is_empty() || p.name.to_lowercase().contains(&query))
                        .cloned()
                        .collect();
                    fta.sort_by_key(|a| a.name.to_lowercase());

                    let mut streaming: Vec<ProviderInfo> = grouped
                        .iter()
                        .filter(|p| {
                            is_primary(p) && !shared::models::is_uk_free_to_air_provider(&p.id)
                        })
                        .filter(|p| query.is_empty() || p.name.to_lowercase().contains(&query))
                        .cloned()
                        .collect();
                    streaming.sort_by_key(|a| a.name.to_lowercase());

                    let mut enabled_niche: Vec<ProviderInfo> = grouped
                        .iter()
                        .filter(|p| !is_primary(p) && p.is_enabled)
                        .filter(|p| query.is_empty() || p.name.to_lowercase().contains(&query))
                        .cloned()
                        .collect();
                    enabled_niche.sort_by_key(|a| a.name.to_lowercase());

                    let mut niche: Vec<ProviderInfo> = grouped
                        .iter()
                        .filter(|p| !is_primary(p) && !p.is_enabled)
                        .filter(|p| query.is_empty() || p.name.to_lowercase().contains(&query))
                        .cloned()
                        .collect();
                    niche.sort_by_key(|a| a.name.to_lowercase());

                    let render_card = |provider: ProviderInfo, extra_class: &'static str| {
                        let id = provider.id.clone();
                        let name = provider.name.clone();
                        let is_enabled = provider.is_enabled;
                        let toggle_id = id.clone();

                        view! {
                            <div class=format!("provider-card {extra_class}").trim().to_string() class:enabled=is_enabled>
                                <div class="provider-info-wrap">
                                    <span class="provider-name">{name.clone()}</span>
                                </div>
                                <div class="provider-toggle-wrap">
                                    <button
                                        type="button"
                                        role="switch"
                                        aria-checked=is_enabled.to_string()
                                        aria-label=format!("Toggle {}", name)
                                        class="provider-switch"
                                        class:active=is_enabled
                                        on:click=move |_| on_toggle.run(toggle_id.clone())
                                    >
                                        <span class="switch-handle" />
                                    </button>
                                </div>
                            </div>
                        }
                    };

                    view! {
                        <div class="provider-grid-sections">
                            {if !fta.is_empty() {
                                view! {
                                    <div class="niche-section-heading">
                                        <span class="niche-title">"UK Free-to-Air"</span>
                                    </div>
                                    <div class="provider-toggle-grid primary-provider-grid fta-provider-grid" aria-label="UK Free-to-Air Providers">
                                        {fta.into_iter().map(|p| render_card(p, "")).collect::<Vec<_>>()}
                                    </div>
                                }.into_any()
                            } else {
                                view! { <span class="fta-empty" /> }.into_any()
                            }}

                            {if !streaming.is_empty() {
                                view! {
                                    <div class="niche-section-heading">
                                        <span class="niche-title">"UK Streaming & Pay TV"</span>
                                    </div>
                                    <div class="provider-toggle-grid primary-provider-grid streaming-provider-grid" aria-label="Primary UK Provider Subscriptions">
                                        {streaming.into_iter().map(|p| render_card(p, "")).collect::<Vec<_>>()}
                                    </div>
                                }.into_any()
                            } else {
                                view! { <span class="streaming-empty" /> }.into_any()
                            }}

                            <div class="niche-providers-container">
                                {if !enabled_niche.is_empty() {
                                    view! {
                                        <div class="niche-section-heading">
                                            <span class="niche-title">"Enabled Additional Services"</span>
                                        </div>
                                        <div class="provider-toggle-grid enabled-niche-provider-grid" aria-label="Enabled Niche Provider Subscriptions">
                                            {enabled_niche.into_iter().map(|p| render_card(p, "niche-card")).collect::<Vec<_>>()}
                                        </div>
                                    }.into_any()
                                } else {
                                    view! { <span class="enabled-niche-empty" /> }.into_any()
                                }}

                                <div
                                    class="niche-providers-section"
                                    class:hidden=move || !is_niche_expanded.get() && search_query.get().trim().is_empty()
                                >
                                    {if !niche.is_empty() {
                                        view! {
                                            <div class="niche-section-heading">
                                                <span class="niche-title">"Additional / Niche Services"</span>
                                            </div>
                                            <div class="provider-toggle-grid niche-provider-grid" aria-label="Niche Provider Subscriptions">
                                                {niche.into_iter().map(|p| render_card(p, "niche-card")).collect::<Vec<_>>()}
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! { <span class="niche-empty" /> }.into_any()
                                    }}
                                </div>
                            </div>
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
}

/// Backward compatible alias for ProviderGrid.
#[component]
pub fn ProviderToggleGrid(
    #[prop(into)] providers: Signal<Vec<ProviderInfo>>,
    on_toggle: Callback<String>,
    #[prop(optional, into)] error_message: Option<Signal<Option<String>>>,
) -> impl IntoView {
    view! {
        {if let Some(err) = error_message {
            view! {
                <ProviderGrid
                    providers=providers
                    on_toggle=on_toggle
                    error_message=err
                />
            }.into_any()
        } else {
            view! {
                <ProviderGrid
                    providers=providers
                    on_toggle=on_toggle
                />
            }.into_any()
        }}
    }
}

pub use super::attribution::AttributionFooter;

pub use super::page::SettingsView;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn given_unconfigured_provider_list_when_rendered_in_settings_grid_then_fta_active_and_paid_inactive(
    ) {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(default_uk_providers());
                let toggled_id = RwSignal::new(String::new());
                let on_toggle = Callback::new(move |id: String| {
                    toggled_id.set(id);
                });

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                // Free-to-air providers active
                for id in ["Toggle BBC iPlayer", "Toggle ITVX", "Toggle Channel 4"] {
                    assert!(html.contains(&format!(
                        r#"aria-label="{}" class="provider-switch active""#,
                        id
                    )));
                }

                // Paid subscription providers inactive without client-side override
                for id in [
                    "Toggle Sky TV",
                    "Toggle Netflix UK",
                    "Toggle Disney+ UK",
                    "Toggle Apple TV+",
                    "Toggle Prime Video UK",
                    "Toggle NOW",
                    "Toggle Paramount+",
                ] {
                    assert!(
                        html.contains(&format!(r#"aria-label="{}" class="provider-switch""#, id))
                    );
                    assert!(!html.contains(&format!(
                        r#"aria-label="{}" class="provider-switch active""#,
                        id
                    )));
                }
            })
            .await;
    }

    #[tokio::test]
    async fn interactive_toggle_event_dispatching_updates_provider_state() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(default_uk_providers());
                let on_toggle = Callback::new(move |id: String| {
                    handle_provider_toggle_optimistic(&id, providers);
                });

                // Toggle BBC off
                on_toggle.run("bbc_iplayer".to_string());
                let bbc = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "bbc_iplayer")
                    .unwrap();
                assert!(!bbc.is_enabled);

                // Toggle Netflix on
                on_toggle.run("netflix_uk".to_string());
                let netflix = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "netflix_uk")
                    .unwrap();
                assert!(netflix.is_enabled);
            })
            .await;
    }

    #[tokio::test]
    async fn interactive_toggle_rollback_restores_state_and_sets_error() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(default_uk_providers());
                let error_message = RwSignal::new(None::<String>);
                let previous = handle_provider_toggle_optimistic("bbc_iplayer", providers);

                assert!(
                    !providers
                        .get()
                        .iter()
                        .find(|p| p.id == "bbc_iplayer")
                        .unwrap()
                        .is_enabled
                );

                handle_provider_toggle_rollback(
                    providers,
                    error_message,
                    previous,
                    "Failed to save toggle",
                );

                assert!(
                    providers
                        .get()
                        .iter()
                        .find(|p| p.id == "bbc_iplayer")
                        .unwrap()
                        .is_enabled
                );
                assert_eq!(
                    error_message.get().as_deref(),
                    Some("Failed to save toggle")
                );
            })
            .await;
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod wasm_tests {
    use super::*;
    use leptos::wasm_bindgen::JsCast;
    use wasm_bindgen_test::*;

    wasm_bindgen_test_configure!(run_in_browser);

    #[wasm_bindgen_test]
    async fn given_unconfigured_provider_list_when_mounted_in_dom_then_fta_active_and_paid_inactive(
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

        let providers = RwSignal::new(default_uk_providers());
        let on_toggle = Callback::new(move |id: String| {
            handle_provider_toggle_optimistic(&id, providers);
        });

        let handle = leptos::mount::mount_to(html_element.clone(), move || {
            view! {
                <ProviderGrid
                    providers=providers.into()
                    on_toggle=on_toggle
                />
            }
        });
        leptos::task::tick().await;

        let bbc = html_element
            .query_selector("button.provider-switch[aria-label=\"Toggle BBC iPlayer\"]")
            .unwrap()
            .unwrap();
        assert!(bbc.class_list().contains("active"));
        assert_eq!(bbc.get_attribute("aria-checked").as_deref(), Some("true"));

        let netflix = html_element
            .query_selector("button.provider-switch[aria-label=\"Toggle Netflix UK\"]")
            .unwrap()
            .unwrap();
        assert!(!netflix.class_list().contains("active"));
        assert_eq!(
            netflix.get_attribute("aria-checked").as_deref(),
            Some("false")
        );

        drop(handle);
    }
}
