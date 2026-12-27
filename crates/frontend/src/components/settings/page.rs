use leptos::prelude::*;
use shared::models::ProviderInfo;

#[allow(unused_imports)]
use super::grid::handle_provider_toggle_rollback;
use super::grid::{default_uk_providers, handle_provider_toggle_optimistic, ProviderToggleGrid};
use super::tabs::{SettingsTab, SettingsTabsNav};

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
    let active_tab = RwSignal::new(
        crate::components::get_current_url_hash()
            .map(|h| SettingsTab::from_hash(&h))
            .unwrap_or_default(),
    );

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
                    Ok(response) if response.ok() => {
                        if let Some(ctx) = leptos::prelude::use_context::<
                            crate::components::UserSubscriptionsContext,
                        >() {
                            ctx.0.set(req.enabled_provider_ids.into_iter().collect());
                        }
                    }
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
                    if resp.ok() {
                        if let Some(ctx) = leptos::prelude::use_context::<
                            crate::components::UserSubscriptionsContext,
                        >() {
                            ctx.0.set(req.enabled_provider_ids.into_iter().collect());
                        }
                    } else {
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
                    <h1 class="hero-title">"Settings"</h1>
                    <p class="hero-subtitle">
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
                    <div class="settings-subscriptions-toolbar">
                        <button
                            type="button"
                            class="btn-reset-defaults"
                            on:click=on_reset_defaults
                        >
                            "Reset to Defaults"
                        </button>
                    </div>
                    <ProviderToggleGrid
                        providers=providers
                        on_toggle=on_toggle
                        error_message=error_message
                    />
                </div>

                <div
                    class="settings-tab-panel"
                    class:hidden=move || active_tab.get() != SettingsTab::Apis
                    role="tabpanel"
                    data-tab-panel="apis"
                >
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

                    <super::uk_schedule_feeds::UkScheduleFeedsSection />
                </div>

                <div
                    class="settings-tab-panel"
                    class:hidden=move || active_tab.get() != SettingsTab::Catalog
                    role="tabpanel"
                    data-tab-panel="catalog"
                >
                    <super::catalog_status::CatalogStatusCard />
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
            </section>
        </main>
    }
}
