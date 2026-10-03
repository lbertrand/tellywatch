use leptos::prelude::*;
use shared::models::ProviderInfo;

/// Returns the 9 canonical UK providers with default enabled state.
pub fn default_uk_providers() -> Vec<ProviderInfo> {
    vec![
        ProviderInfo {
            id: "bbc_iplayer".into(),
            name: "BBC iPlayer".into(),
            provider_type: "free_to_air".into(),
            is_enabled: true,
            icon_slug: Some("bbc_iplayer".into()),
        },
        ProviderInfo {
            id: "itvx".into(),
            name: "ITVX".into(),
            provider_type: "free_to_air".into(),
            is_enabled: true,
            icon_slug: Some("itvx".into()),
        },
        ProviderInfo {
            id: "channel4".into(),
            name: "Channel 4".into(),
            provider_type: "free_to_air".into(),
            is_enabled: true,
            icon_slug: Some("channel4".into()),
        },
        ProviderInfo {
            id: "sky_tv".into(),
            name: "Sky TV".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: Some("sky_tv".into()),
        },
        ProviderInfo {
            id: "netflix_uk".into(),
            name: "Netflix UK".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: Some("netflix_uk".into()),
        },
        ProviderInfo {
            id: "disney_plus_uk".into(),
            name: "Disney+ UK".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: Some("disney_plus_uk".into()),
        },
        ProviderInfo {
            id: "apple_tv_plus".into(),
            name: "Apple TV+".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: Some("apple_tv_plus".into()),
        },
        ProviderInfo {
            id: "prime_video_uk".into(),
            name: "Prime Video UK".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: Some("prime_video_uk".into()),
        },
        ProviderInfo {
            id: "now_tv".into(),
            name: "NOW".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: Some("now_tv".into()),
        },
        ProviderInfo {
            id: "paramount_plus".into(),
            name: "Paramount+".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: Some("paramount_plus".into()),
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

/// Interactive toggle grid component rendering provider cards with status badges and switches.
#[component]
pub fn ProviderToggleGrid(
    #[prop(into)] providers: Signal<Vec<ProviderInfo>>,
    on_toggle: Callback<String>,
    #[prop(optional, into)] error_message: Option<Signal<Option<String>>>,
) -> impl IntoView {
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
            <div class="provider-toggle-grid" aria-label="UK Provider Subscriptions">
                {move || {
                    let list = providers.get();
                    if list.is_empty() {
                        view! {
                            <div class="provider-empty-state">
                                <p class="empty-title">"No Providers Configured"</p>
                                <p class="empty-desc">"No UK broadcast or streaming providers are currently configured."</p>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            {list.into_iter().map(|provider| {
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
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}

/// Settings view container displaying UK subscription grid and settings management.
#[component]
pub fn SettingsView(
    #[prop(optional)] initial_providers: Option<Vec<ProviderInfo>>,
    #[prop(optional)] initial_tmdb_configured: Option<bool>,
    #[prop(optional)] is_configured: Option<Signal<bool>>,
    #[prop(optional)] on_update_tmdb_key: Option<Callback<()>>,
) -> impl IntoView {
    let providers = RwSignal::new(initial_providers.unwrap_or_else(default_uk_providers));
    let error_message = RwSignal::new(None::<String>);
    let internal_configured = RwSignal::new(initial_tmdb_configured.unwrap_or(false));
    let tmdb_configured: Signal<bool> = match is_configured {
        Some(sig) => sig,
        None => internal_configured.into(),
    };

    #[cfg(target_arch = "wasm32")]
    {
        if is_configured.is_none() {
            leptos::task::spawn_local(async move {
                if let Ok(response) = gloo_net::http::Request::get("/api/v1/config").send().await {
                    if response.ok() {
                        if let Ok(config) = response.json::<shared::models::ConfigResponse>().await
                        {
                            internal_configured.set(config.is_configured);
                        }
                    }
                }
            });
        }

        leptos::task::spawn_local(async move {
            if let Ok(response) = gloo_net::http::Request::get("/api/v1/config/subscriptions")
                .send()
                .await
            {
                if response.ok() {
                    if let Ok(fetched) = response.json::<Vec<ProviderInfo>>().await {
                        providers.set(fetched);
                    }
                }
            }
        });
    }

    let on_toggle = Callback::new(move |provider_id: String| {
        #[allow(unused_variables)]
        let previous = handle_provider_toggle_optimistic(&provider_id, providers);
        error_message.set(None);

        #[allow(unused_variables)]
        let enabled_ids: Vec<String> = providers
            .get_untracked()
            .into_iter()
            .filter(|p| p.is_enabled)
            .map(|p| p.id)
            .collect();

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            let req = shared::models::SubscriptionUpdateRequest {
                enabled_provider_ids: enabled_ids,
            };
            match gloo_net::http::Request::post("/api/v1/config/subscriptions").json(&req) {
                Ok(request) => match request.send().await {
                    Ok(response) if response.ok() => {}
                    _ => {
                        handle_provider_toggle_rollback(
                            providers,
                            error_message,
                            previous,
                            "Failed to update subscription. Reverting change.",
                        );
                    }
                },
                Err(_) => {
                    handle_provider_toggle_rollback(
                        providers,
                        error_message,
                        previous,
                        "Failed to prepare subscription update. Reverting change.",
                    );
                }
            }
        });
    });

    let on_reset_defaults = move |_| {
        #[allow(unused_variables)]
        let previous = providers.get_untracked();
        let defaults = default_uk_providers();
        providers.set(defaults.clone());
        error_message.set(None);

        #[allow(unused_variables)]
        let enabled_ids: Vec<String> = defaults.into_iter().map(|p| p.id).collect();

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            let req = shared::models::SubscriptionUpdateRequest {
                enabled_provider_ids: enabled_ids,
            };
            if let Ok(request) =
                gloo_net::http::Request::post("/api/v1/config/subscriptions").json(&req)
            {
                if let Ok(resp) = request.send().await {
                    if !resp.ok() {
                        handle_provider_toggle_rollback(
                            providers,
                            error_message,
                            previous,
                            "Failed to reset subscriptions to defaults.",
                        );
                    }
                }
            }
        });
    };

    view! {
        <main class="midnight-main settings-container">
            <section class="settings-hero">
                <div class="settings-hero-content">
                    <h1 class="hero-title">"UK Provider Subscriptions & Settings"</h1>
                    <p class="hero-subtitle">
                        "Configure your UK broadcast and streaming subscriptions to filter your schedule drops and releases."
                    </p>
                    <div class="settings-actions">
                        <button
                            type="button"
                            class="btn-reset-defaults"
                            on:click=on_reset_defaults
                        >
                            "Reset to Defaults"
                        </button>
                    </div>
                </div>

                <super::catalog_status::CatalogStatusCard />

                <section class="settings-integration-section" aria-label="TMDB API Integration">

                    <div class="integration-header">
                        <div class="integration-info">
                            <h2 class="integration-title">"TMDB API Integration"</h2>
                            <p class="integration-subtitle">
                                "Manage your TMDB API credentials for metadata fetching and broadcast schedule matching."
                            </p>
                        </div>
                        <div class="integration-controls">
                            <div class="integration-status-wrap">
                                <span class="status-label">"Status:"</span>
                                {move || {
                                    let connected = tmdb_configured.get();
                                    let badge_class = if connected {
                                        "integration-status-badge status-connected"
                                    } else {
                                        "integration-status-badge status-missing"
                                    };
                                    let status_text = if connected {
                                        "Status: Connected"
                                    } else {
                                        "Status: Missing"
                                    };
                                    view! {
                                        <span class=badge_class role="status">
                                            {status_text}
                                        </span>
                                    }
                                }}
                            </div>
                            <button
                                type="button"
                                class="btn-update-tmdb-key"
                                on:click=move |_| {
                                    if let Some(cb) = on_update_tmdb_key {
                                        cb.run(());
                                    }
                                }
                            >
                                "Update TMDB Key"
                            </button>
                        </div>
                    </div>
                </section>

                <ProviderToggleGrid
                    providers=providers
                    on_toggle=on_toggle
                    error_message=error_message
                />
            </section>
        </main>
    }
}
