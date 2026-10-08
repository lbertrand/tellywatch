use leptos::prelude::*;
use shared::models::ProviderInfo;

/// Returns the 10 canonical UK providers with default enabled state and display priority < 50.
pub fn default_uk_providers() -> Vec<ProviderInfo> {
    vec![
        ProviderInfo {
            id: "bbc_iplayer".into(),
            name: "BBC iPlayer".into(),
            provider_type: "free_to_air".into(),
            is_enabled: true,
            icon_slug: Some("bbc_iplayer".into()),
            display_priority: 1,
        },
        ProviderInfo {
            id: "itvx".into(),
            name: "ITVX".into(),
            provider_type: "free_to_air".into(),
            is_enabled: true,
            icon_slug: Some("itvx".into()),
            display_priority: 2,
        },
        ProviderInfo {
            id: "channel4".into(),
            name: "Channel 4".into(),
            provider_type: "free_to_air".into(),
            is_enabled: true,
            icon_slug: Some("channel4".into()),
            display_priority: 3,
        },
        ProviderInfo {
            id: "sky_tv".into(),
            name: "Sky TV".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: Some("sky_tv".into()),
            display_priority: 4,
        },
        ProviderInfo {
            id: "netflix_uk".into(),
            name: "Netflix UK".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: Some("netflix_uk".into()),
            display_priority: 5,
        },
        ProviderInfo {
            id: "disney_plus_uk".into(),
            name: "Disney+ UK".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: Some("disney_plus_uk".into()),
            display_priority: 6,
        },
        ProviderInfo {
            id: "apple_tv_plus".into(),
            name: "Apple TV+".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: Some("apple_tv_plus".into()),
            display_priority: 7,
        },
        ProviderInfo {
            id: "prime_video_uk".into(),
            name: "Prime Video UK".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: Some("prime_video_uk".into()),
            display_priority: 8,
        },
        ProviderInfo {
            id: "now_tv".into(),
            name: "NOW".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: Some("now_tv".into()),
            display_priority: 9,
        },
        ProviderInfo {
            id: "paramount_plus".into(),
            name: "Paramount+".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: Some("paramount_plus".into()),
            display_priority: 10,
        },
    ]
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
                    let is_primary = |p: &ProviderInfo| {
                        p.is_curated_uk()
                            || (p.display_priority < 50 && p.provider_type != "dynamic")
                    };

                    let primary: Vec<ProviderInfo> = grouped
                        .iter()
                        .filter(|p| is_primary(p))
                        .filter(|p| query.is_empty() || p.name.to_lowercase().contains(&query))
                        .cloned()
                        .collect();

                    let niche: Vec<ProviderInfo> = grouped
                        .iter()
                        .filter(|p| !is_primary(p))
                        .filter(|p| query.is_empty() || p.name.to_lowercase().contains(&query))
                        .cloned()
                        .collect();

                    view! {
                        <div class="provider-grid-sections">
                            <div class="provider-toggle-grid primary-provider-grid" aria-label="Primary UK Provider Subscriptions">
                                {primary.into_iter().map(|provider| {
                                    let id = provider.id.clone();
                                    let name = provider.name.clone();
                                    let is_enabled = provider.is_enabled;
                                    let toggle_id = id.clone();

                                    view! {
                                        <div class="provider-card" class:enabled=is_enabled>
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
                                }).collect::<Vec<_>>()}
                            </div>

                            <div class="niche-providers-container">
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
                                                {niche.into_iter().map(|provider| {
                                                    let id = provider.id.clone();
                                                    let name = provider.name.clone();
                                                    let is_enabled = provider.is_enabled;
                                                    let toggle_id = id.clone();

                                                    view! {
                                                        <div class="provider-card niche-card" class:enabled=is_enabled>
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
                                                }).collect::<Vec<_>>()}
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
