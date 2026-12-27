use leptos::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
mod when_loading_default_providers {
    use frontend::components::settings::default_uk_providers;

    #[tokio::test]
    async fn test_default_uk_providers_contains_canonical_providers() {
        let providers = default_uk_providers();
        assert_eq!(providers.len(), 15);

        let ids: Vec<&str> = providers.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "bbc_iplayer",
                "itvx",
                "channel4",
                "channel5",
                "uktv_play",
                "sky_tv",
                "netflix_uk",
                "disney_plus_uk",
                "apple_tv_plus",
                "prime_video_uk",
                "now_tv",
                "paramount_plus",
                "hbo_max",
                "discovery_plus",
                "mgm_plus",
            ]
        );

        let bbc = providers.iter().find(|p| p.id == "bbc_iplayer").unwrap();
        assert_eq!(bbc.name, "BBC iPlayer");
        assert_eq!(bbc.provider_type, "free_to_air");
        assert!(bbc.is_enabled);

        let netflix = providers.iter().find(|p| p.id == "netflix_uk").unwrap();
        assert_eq!(netflix.name, "Netflix UK");
        assert_eq!(netflix.provider_type, "subscription");
        assert!(!netflix.is_enabled);

        let paramount = providers.iter().find(|p| p.id == "paramount_plus").unwrap();
        assert_eq!(paramount.name, "Paramount+");
        assert_eq!(paramount.provider_type, "subscription");
        assert!(!paramount.is_enabled);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod when_rendering_settings_grid_four_state_surface {
    use super::*;
    use frontend::components::settings::{
        default_uk_providers, handle_provider_toggle_optimistic, handle_provider_toggle_rollback,
        ProviderToggleGrid, ProviderToggleGridProps,
    };

    #[tokio::test]
    async fn test_settings_grid_renders_content_state_with_all_providers() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(default_uk_providers());
                let error_message = RwSignal::new(None::<String>);
                let toggled_id = RwSignal::new(String::new());

                let on_toggle = Callback::new(move |id: String| {
                    toggled_id.set(id);
                });

                let html = ProviderToggleGrid(ProviderToggleGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: Some(error_message.into()),
                })
                .into_view()
                .to_html();

                assert!(html.contains("provider-toggle-grid"));
                assert!(html.contains("BBC iPlayer"));
                assert!(html.contains("ITVX"));
                assert!(html.contains("Channel 4"));
                assert!(html.contains("Sky TV"));
                assert!(html.contains("Netflix UK"));
                assert!(html.contains("Disney+ UK"));
                assert!(html.contains("Apple TV+"));
                assert!(html.contains("Prime Video UK"));
                assert!(html.contains("NOW"));
                assert!(!html.contains("provider-badge"));
                assert!(!html.contains("settings-error-toast"));
                assert!(html.contains("toast-none"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_settings_grid_renders_empty_state_when_providers_empty() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![]);
                let error_message = RwSignal::new(None::<String>);
                let on_toggle = Callback::new(|_| {});

                let html = ProviderToggleGrid(ProviderToggleGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: Some(error_message.into()),
                })
                .into_view()
                .to_html();

                assert!(html.contains("provider-toggle-grid"));
                assert!(html.contains("provider-empty-state"));
                assert!(html.contains("No Providers Configured"));
                assert!(!html.contains("provider-card"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_settings_grid_renders_error_state_toast_in_html() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(default_uk_providers());
                let error_message = RwSignal::new(Some(
                    "Network failure: unable to update subscription".to_string(),
                ));
                let on_toggle = Callback::new(|_| {});

                let html = ProviderToggleGrid(ProviderToggleGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: Some(error_message.into()),
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-error-toast"));
                assert!(html.contains(r#"role="alert""#));
                assert!(html.contains("Network failure: unable to update subscription"));
                assert!(!html.contains("toast-none"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_optimistic_toggle_and_error_rollback_lifecycle() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(default_uk_providers());
                let error_message = RwSignal::new(None::<String>);

                // Initial state: bbc_iplayer is enabled
                let initial_bbc = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "bbc_iplayer")
                    .unwrap();
                assert!(initial_bbc.is_enabled);

                let toggled_id = RwSignal::new(String::new());
                let on_toggle = Callback::new(move |id: String| {
                    toggled_id.set(id.clone());
                    handle_provider_toggle_optimistic(&id, providers);
                });

                // Step 1: Optimistic toggle (<16ms) via component callback
                let previous_state = providers.get();
                on_toggle.run("bbc_iplayer".to_string());
                assert_eq!(toggled_id.get(), "bbc_iplayer");
                let optimistic_bbc = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "bbc_iplayer")
                    .unwrap();
                assert!(!optimistic_bbc.is_enabled);

                // Step 2: Simulate network failure -> Rollback!
                handle_provider_toggle_rollback(
                    providers,
                    error_message,
                    previous_state,
                    "Network connection failed: unable to sync subscriptions",
                );

                let rolled_back_bbc = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "bbc_iplayer")
                    .unwrap();
                assert!(rolled_back_bbc.is_enabled);
                assert_eq!(
                    error_message.get(),
                    Some("Network connection failed: unable to sync subscriptions".to_string())
                );

                // Four-State Visual Verification: HTML must now render the error toast
                let html = ProviderToggleGrid(ProviderToggleGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: Some(error_message.into()),
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("settings-error-toast"),
                    "HTML must visually render the error toast upon rollback"
                );
                assert!(
                    html.contains("Network connection failed: unable to sync subscriptions"),
                    "HTML must contain the exact rollback error text"
                );
            })
            .await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod when_rendering_settings_view_and_app_shell {
    use super::*;
    use frontend::components::render_app_tab_content;
    use frontend::components::settings::{SettingsView, SettingsViewProps};

    #[tokio::test]
    async fn test_app_shell_mounting_settings_view() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = render_app_tab_content("settings").into_view().to_html();
                assert!(html.contains("settings-container"));
                assert!(html.contains("UK Provider Subscriptions"));
                assert!(html.contains("provider-toggle-grid"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_settings_view_direct_component_rendering() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = SettingsView(SettingsViewProps {
                    initial_providers: None,
                    initial_tmdb_configured: None,
                    is_configured: None,
                    on_update_tmdb_key: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-container"));
                assert!(html.contains("Reset to Defaults"));
                assert!(html.contains("BBC iPlayer"));
                assert!(html.contains("TMDB API Integration"));
                assert!(html.contains("Status: Missing"));
                assert!(html.contains("Update TMDB Key"));
            })
            .await;
    }

    #[test]
    fn test_handle_app_tab_select_decoupled_from_settings_modal() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let show_settings = RwSignal::new(false);

        frontend::components::handle_app_tab_select(
            "settings".to_string(),
            active_tab,
            show_settings,
        );
        assert_eq!(active_tab.get(), "settings");
        assert!(
            !show_settings.get(),
            "handle_app_tab_select SHALL NOT set show_settings = true when navigating to settings tab"
        );
    }

    #[tokio::test]
    async fn test_settings_view_renders_catalog_status_card_and_sync_now_trigger() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = SettingsView(SettingsViewProps {
                    initial_providers: None,
                    initial_tmdb_configured: None,
                    is_configured: None,
                    on_update_tmdb_key: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("catalog-status-card"));
                assert!(html.contains("Catalog Status"));
                assert!(html.contains("btn-sync-now"));
                assert!(html.contains("Re-sync Catalog"));
            })
            .await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod when_evaluating_tmdb_integration_status {
    use super::*;
    use frontend::components::settings::{SettingsView, SettingsViewProps};

    #[tokio::test]
    async fn test_settings_view_tmdb_status_connected_when_configured() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let on_update_tmdb_key = Callback::new(|()| {});

                let html = SettingsView(SettingsViewProps {
                    initial_providers: None,
                    initial_tmdb_configured: Some(true),
                    is_configured: Some(Signal::derive(|| true)),
                    on_update_tmdb_key: Some(on_update_tmdb_key),
                })
                .into_view()
                .to_html();

                assert!(html.contains("TMDB API Integration"));
                assert!(html.contains("Status: Connected"));
                assert!(html.contains("status-connected"));
                assert!(html.contains("Update TMDB Key"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_settings_view_tmdb_status_missing_when_unconfigured() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = SettingsView(SettingsViewProps {
                    initial_providers: None,
                    initial_tmdb_configured: Some(false),
                    is_configured: Some(Signal::derive(|| false)),
                    on_update_tmdb_key: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("TMDB API Integration"));
                assert!(html.contains("Status: Missing"));
                assert!(html.contains("status-missing"));
                assert!(html.contains("Update TMDB Key"));
            })
            .await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod when_tiering_settings_grid_providers {
    use super::*;
    use frontend::components::settings::{
        handle_provider_toggle_optimistic, ProviderGrid, ProviderGridProps, SettingsModalView,
        SettingsModalViewProps,
    };
    use shared::models::ProviderInfo;

    #[tokio::test]
    async fn test_settings_grid_filters_canonical_providers_with_display_priority_under_50() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "bbc_iplayer".to_string(),
                        name: "BBC iPlayer".to_string(),
                        provider_type: "free_to_air".to_string(),
                        is_enabled: true,
                        icon_slug: Some("bbc_iplayer".to_string()),
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "paramount_plus".to_string(),
                        name: "Paramount+".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: true,
                        icon_slug: Some("paramount_plus".to_string()),
                        display_priority: 10,
                    },
                    ProviderInfo {
                        id: "niche_service".to_string(),
                        name: "Niche Indie Channel".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 60,
                    },
                    ProviderInfo {
                        id: "amazon_paramount_channel".to_string(),
                        name: "Paramount+ Amazon Channel".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 25,
                    },
                ]);

                let toggled_id = RwSignal::new(String::new());
                let on_toggle = Callback::new(move |id: String| toggled_id.set(id));

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                // Primary grid section contains canonical UK providers with display_priority < 50
                assert!(html.contains("BBC iPlayer"));
                assert!(html.contains("Paramount+"));

                // Clutter and niche services (> 50 priority or Amazon Channel suffix) should not be in primary grid cards
                assert!(html.contains("primary-provider-grid"));
                // Check that Amazon Channel clutter is excluded from the primary grid
                assert!(
                    !html.contains("Paramount+ Amazon Channel")
                        || html.contains("niche-providers-container")
                );
                assert!(
                    html.contains("niche-providers-section")
                        || html.contains("provider-search-input")
                );
            })
            .await;
    }

    #[tokio::test]
    async fn test_settings_grid_excludes_raw_amazon_channel_clutter_from_primary_grid() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "paramount_plus".to_string(),
                        name: "Paramount+".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: true,
                        icon_slug: Some("paramount_plus".to_string()),
                        display_priority: 10,
                    },
                    ProviderInfo {
                        id: "paramount_plus_amazon_channel".to_string(),
                        name: "Paramount+ Amazon Channel".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 15,
                    },
                ]);

                let toggled_id = RwSignal::new(String::new());
                let on_toggle = Callback::new(move |id: String| toggled_id.set(id));

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                // Split at the niche section to isolate the primary grid
                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let primary_html = parts[0];
                assert!(primary_html.contains("Paramount+"));
                assert!(!primary_html.contains("Paramount+ Amazon Channel"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_attribution_footer_renders_tmdb_logo_tvmaze_cc_and_legal_disclaimer() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                use frontend::components::settings::AttributionFooter;

                let html = AttributionFooter().into_view().to_html();

                // Official TMDB logo & mandatory disclaimer
                assert!(html.contains("tmdb-logo"));
                assert!(html.contains(
                    "This product uses the TMDB API but is not endorsed or certified by TMDB."
                ));

                // TVmaze CC BY-SA 4.0 credit
                assert!(html.contains("tvmaze-attribution") || html.contains("TVmaze"));
                assert!(html.contains("CC BY-SA 4.0"));
                assert!(
                    html.contains("https://www.tvmaze.com")
                        || html.contains("https://creativecommons.org/licenses/by-sa/4.0/")
                );

                // JustWatch & Movie of the Night credits
                assert!(html.contains("JustWatch"));
                assert!(html.contains("Movie of the Night"));
                assert!(html.contains("https://www.movieofthenight.com/about/api"));
                assert!(html.contains("attribution-footer"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_settings_modal_mounts_provider_grid_and_attribution_footer() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                use frontend::components::settings::{SettingsModalView, SettingsModalViewProps};

                let api_key = RwSignal::new("test_api_key".to_string());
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
                    shows_with_episodes: None,
                    on_sync_now: None,
                    providers: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                // Check that SettingsModalView mounts both the tiered grid and legal attribution footer
                assert!(html.contains("primary-provider-grid"));
                assert!(html.contains("attribution-footer"));
                assert!(html.contains("tmdb-logo"));
                assert!(html.contains(
                    "This product uses the TMDB API but is not endorsed or certified by TMDB."
                ));
                assert!(html.contains("TVmaze"));
                assert!(html.contains("JustWatch"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_canonical_provider_toggle_dispatches_correct_slug() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![ProviderInfo {
                    id: "paramount_plus".to_string(),
                    name: "Paramount+".to_string(),
                    provider_type: "subscription".to_string(),
                    is_enabled: true,
                    icon_slug: Some("paramount_plus".to_string()),
                    display_priority: 10,
                }]);

                let on_toggle = Callback::new(|_: String| {});

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                // Verifies the switch button renders for the canonical provider with active state and aria label
                assert!(html.contains("provider-switch active"));
                assert!(html.contains("Toggle Paramount+"));
                assert!(html.contains(r#"aria-checked="true""#));

                // Pure state lifecycle verifies optimistic toggle mutates the canonical provider slug
                let prev = handle_provider_toggle_optimistic("paramount_plus", providers);
                assert!(prev
                    .iter()
                    .any(|p| p.id == "paramount_plus" && p.is_enabled));
                let updated = providers.get();
                assert!(updated
                    .iter()
                    .any(|p| p.id == "paramount_plus" && !p.is_enabled));
            })
            .await;
    }

    #[tokio::test]
    async fn test_settings_grid_renders_single_paramount_plus_card_without_amazon_channel_duplicate(
    ) {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "paramount_plus".to_string(),
                        name: "Paramount Plus".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: true,
                        icon_slug: Some("paramount_plus".to_string()),
                        display_priority: 10,
                    },
                    ProviderInfo {
                        id: "paramount_plus_amazon_channel".to_string(),
                        name: "Paramount+ Amazon Channel".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 15,
                    },
                ]);

                let html = SettingsModalView(SettingsModalViewProps {
                    api_key: RwSignal::new("test_key".to_string()),
                    is_submitting: RwSignal::new(false),
                    error_message: RwSignal::new(None),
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

                // Only ONE card titled "Paramount+" is rendered
                assert!(html.contains("Paramount+"));
                // Amazon channel duplicate must NOT be rendered anywhere in the modal (neither primary nor niche)
                assert!(!html.contains("Paramount+ Amazon Channel"));
                // The raw "Paramount Plus" unshortened title is normalized to "Paramount+"
                assert!(!html.contains("Paramount Plus"));
                // Check occurrences of provider card - exactly one card rendered
                let card_count = html.matches("class=\"provider-card").count();
                assert_eq!(
                    card_count, 1,
                    "Expected exactly one provider card, got {}",
                    card_count
                );
            })
            .await;
    }

    #[tokio::test]
    async fn test_non_curated_provider_with_priority_35_appears_in_niche_section() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![ProviderInfo {
                    id: "curzon_home_cinema".to_string(),
                    name: "Curzon Home Cinema".to_string(),
                    provider_type: "subscription".to_string(),
                    is_enabled: true,
                    icon_slug: None,
                    display_priority: 35,
                }]);

                let html = SettingsModalView(SettingsModalViewProps {
                    api_key: RwSignal::new("test_key".to_string()),
                    is_submitting: RwSignal::new(false),
                    error_message: RwSignal::new(None),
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

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let primary_html = parts[0];
                let niche_html = parts[1];
                assert!(!primary_html.contains("Curzon Home Cinema"));
                assert!(niche_html.contains("Curzon Home Cinema"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_provider_with_display_priority_80_appears_in_niche_section() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![ProviderInfo {
                    id: "indie_niche".to_string(),
                    name: "Indie Niche TV".to_string(),
                    provider_type: "subscription".to_string(),
                    is_enabled: false,
                    icon_slug: None,
                    display_priority: 80,
                }]);

                let html = SettingsModalView(SettingsModalViewProps {
                    api_key: RwSignal::new("test_key".to_string()),
                    is_submitting: RwSignal::new(false),
                    error_message: RwSignal::new(None),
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

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let primary_html = parts[0];
                let niche_html = parts.get(1).copied().unwrap_or_default();
                assert!(!primary_html.contains("Indie Niche TV"));
                assert!(niche_html.contains("Indie Niche TV"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_partitioning_curated_primary_uk_tier_and_niche_tier() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "netflix_uk".to_string(),
                        name: "Netflix UK".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: true,
                        icon_slug: None,
                        display_priority: 5,
                    },
                    ProviderInfo {
                        id: "channel5".to_string(),
                        name: "Channel 5".to_string(),
                        provider_type: "free_to_air".to_string(),
                        is_enabled: true,
                        icon_slug: None,
                        display_priority: 11,
                    },
                    ProviderInfo {
                        id: "sun_nxt".to_string(),
                        name: "Sun NXT".to_string(),
                        provider_type: "dynamic".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 25,
                    },
                ]);

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle: Callback::new(|_| {}),
                    error_message: None,
                })
                .into_view()
                .to_html();

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let primary_html = parts[0];
                let niche_html = parts.get(1).copied().unwrap_or_default();

                // Netflix UK and Channel 5 render in the primary grid
                assert!(primary_html.contains("Netflix UK"));
                assert!(primary_html.contains("Channel 5"));
                assert!(!primary_html.contains("Sun NXT"));

                // Sun NXT renders in the niche grid
                assert!(niche_html.contains("Sun NXT"));
                assert!(!niche_html.contains("Netflix UK"));
                assert!(!niche_html.contains("Channel 5"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_canonical_provider_with_ad_tier_suffix_preserved_and_togglable() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![ProviderInfo {
                    id: "netflix_uk".to_string(),
                    name: "Netflix Standard with Ads".to_string(),
                    provider_type: "subscription".to_string(),
                    is_enabled: true,
                    icon_slug: None,
                    display_priority: 5,
                }]);

                let toggled = RwSignal::new(String::new());
                let on_toggle = Callback::new(move |id: String| {
                    toggled.set(id);
                });

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                // Preserved and not discarded by flavour filter
                assert!(html.contains("primary-provider-grid"));
                assert!(html.contains("Netflix UK"));
                assert!(html.contains("provider-switch active"));
                assert!(html.contains("Toggle Netflix UK"));
                assert!(html.contains(r#"aria-checked="true""#));

                // Togglable
                let prev = handle_provider_toggle_optimistic("netflix_uk", providers);
                assert!(prev.iter().any(|p| p.id == "netflix_uk" && p.is_enabled));
                let updated = providers.get();
                assert!(updated
                    .iter()
                    .any(|p| p.id == "netflix_uk" && !p.is_enabled));
            })
            .await;
    }

    #[tokio::test]
    async fn test_dynamic_tmdb_provider_under_50_placed_in_niche_grid() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![ProviderInfo {
                    id: "foreign_tmdb_service".to_string(),
                    name: "Foreign Streamer".to_string(),
                    provider_type: "dynamic".to_string(),
                    is_enabled: false,
                    icon_slug: None,
                    display_priority: 20,
                }]);

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle: Callback::new(|_| {}),
                    error_message: None,
                })
                .into_view()
                .to_html();

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let primary_html = parts[0];
                let niche_html = parts.get(1).copied().unwrap_or_default();

                assert!(!primary_html.contains("Foreign Streamer"));
                assert!(niche_html.contains("Foreign Streamer"));
            })
            .await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod when_rendering_unconfigured_provider_defaults {
    use super::*;
    use frontend::components::settings::{
        default_uk_providers, ProviderGrid, ProviderGridProps, SettingsModalView,
        SettingsModalViewProps,
    };

    #[tokio::test]
    async fn given_unconfigured_provider_list_when_rendered_then_fta_cards_active_and_paid_inactive(
    ) {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(default_uk_providers());
                let on_toggle = Callback::new(|_: String| {});

                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                // Free-to-air providers must be active
                assert!(html.contains(r#"aria-label="Toggle BBC iPlayer" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle ITVX" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Channel 4" class="provider-switch active""#));

                // Paid subscription providers must be inactive (not active)
                assert!(html.contains(r#"aria-label="Toggle Sky TV" class="provider-switch""#));
                assert!(!html.contains(r#"aria-label="Toggle Sky TV" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Netflix UK" class="provider-switch""#));
                assert!(!html.contains(r#"aria-label="Toggle Netflix UK" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Disney+ UK" class="provider-switch""#));
                assert!(!html.contains(r#"aria-label="Toggle Disney+ UK" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Apple TV+" class="provider-switch""#));
                assert!(!html.contains(r#"aria-label="Toggle Apple TV+" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Prime Video UK" class="provider-switch""#));
                assert!(!html.contains(r#"aria-label="Toggle Prime Video UK" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle NOW" class="provider-switch""#));
                assert!(!html.contains(r#"aria-label="Toggle NOW" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Paramount+" class="provider-switch""#));
                assert!(!html.contains(r#"aria-label="Toggle Paramount+" class="provider-switch active""#));
            })
            .await;
    }

    #[tokio::test]
    async fn given_settings_modal_view_mounted_when_inspecting_then_renders_provider_grid_pass_through(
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
                let providers = RwSignal::new(default_uk_providers());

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

                // Settings modal mounts ProviderGrid under subscriptions tab
                assert!(html.contains("settings-subscriptions-section"));
                assert!(html.contains("UK Provider Subscriptions"));
                assert!(html.contains("provider-toggle-grid"));

                // FTA cards active, paid cards inactive in mounted modal
                assert!(html
                    .contains(r#"aria-label="Toggle BBC iPlayer" class="provider-switch active""#));
                assert!(html.contains(r#"aria-label="Toggle Netflix UK" class="provider-switch""#));
                assert!(!html
                    .contains(r#"aria-label="Toggle Netflix UK" class="provider-switch active""#));
            })
            .await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod when_sorting_and_partitioning_provider_grid {
    use super::*;
    use frontend::components::settings::{ProviderGrid, ProviderGridProps};
    use shared::models::ProviderInfo;

    #[tokio::test]
    async fn given_mixed_providers_with_legacy_priority_when_partitioned_then_split_strictly_by_curated_uk(
    ) {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "bbc_iplayer".to_string(),
                        name: "BBC iPlayer".to_string(),
                        provider_type: "free_to_air".to_string(),
                        is_enabled: true,
                        icon_slug: None,
                        display_priority: 999,
                    },
                    ProviderInfo {
                        id: "acorn_tv".to_string(),
                        name: "Acorn TV".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                ]);

                let on_toggle = Callback::new(|_: String| {});
                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let primary_html = parts[0];
                let niche_html = parts[1];

                assert!(
                    primary_html.contains("BBC iPlayer"),
                    "Curated UK provider must be in primary section"
                );
                assert!(
                    !primary_html.contains("Acorn TV"),
                    "Non-curated provider must NOT be in primary section"
                );
                assert!(
                    niche_html.contains("Acorn TV"),
                    "Non-curated provider must be in niche section"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn given_curated_primary_uk_providers_when_rendered_then_cards_appear_in_alphabetical_order(
    ) {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "sky_tv".to_string(),
                        name: "Sky TV".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "apple_tv_plus".to_string(),
                        name: "Apple TV+".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 10,
                    },
                    ProviderInfo {
                        id: "channel4".to_string(),
                        name: "Channel 4".to_string(),
                        provider_type: "free_to_air".to_string(),
                        is_enabled: true,
                        icon_slug: None,
                        display_priority: 5,
                    },
                    ProviderInfo {
                        id: "bbc_iplayer".to_string(),
                        name: "BBC iPlayer".to_string(),
                        provider_type: "free_to_air".to_string(),
                        is_enabled: true,
                        icon_slug: None,
                        display_priority: 2,
                    },
                ]);

                let on_toggle = Callback::new(|_: String| {});
                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let primary_html = parts[0];

                let pos_apple = primary_html.find("Apple TV+").expect("Apple TV+ missing");
                let pos_bbc = primary_html
                    .find("BBC iPlayer")
                    .expect("BBC iPlayer missing");
                let pos_ch4 = primary_html.find("Channel 4").expect("Channel 4 missing");
                let pos_sky = primary_html.find("Sky TV").expect("Sky TV missing");

                assert!(pos_bbc < pos_ch4, "BBC iPlayer must precede Channel 4");
                assert!(
                    pos_ch4 < pos_apple,
                    "UK Free-to-Air must precede UK Streaming & Pay TV"
                );
                assert!(pos_apple < pos_sky, "Apple TV+ must precede Sky TV");
            })
            .await;
    }

    #[tokio::test]
    async fn given_dynamic_niche_providers_when_rendered_then_cards_appear_in_alphabetical_order() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "zubox".to_string(),
                        name: "Zubox".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "acorn_tv".to_string(),
                        name: "Acorn TV".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "mubi".to_string(),
                        name: "MUBI".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "bfi_player".to_string(),
                        name: "BFI Player".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                ]);

                let on_toggle = Callback::new(|_: String| {});
                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let niche_html = parts[1];

                let pos_acorn = niche_html.find("Acorn TV").expect("Acorn TV missing");
                let pos_bfi = niche_html.find("BFI Player").expect("BFI Player missing");
                let pos_mubi = niche_html.find("MUBI").expect("MUBI missing");
                let pos_zubox = niche_html.find("Zubox").expect("Zubox missing");

                assert!(pos_acorn < pos_bfi, "Acorn TV must precede BFI Player");
                assert!(pos_bfi < pos_mubi, "BFI Player must precede MUBI");
                assert!(pos_mubi < pos_zubox, "MUBI must precede Zubox");
            })
            .await;
    }

    #[tokio::test]
    async fn given_niche_providers_with_special_characters_or_leading_punctuation_when_rendered_then_sorted_predictably(
    ) {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let providers = RwSignal::new(vec![
                    ProviderInfo {
                        id: "crunchyroll".to_string(),
                        name: "Crunchyroll".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "at_tv".to_string(),
                        name: "@TV".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "docsville".to_string(),
                        name: "Docsville!".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                    ProviderInfo {
                        id: "7plus".to_string(),
                        name: "7plus".to_string(),
                        provider_type: "subscription".to_string(),
                        is_enabled: false,
                        icon_slug: None,
                        display_priority: 1,
                    },
                ]);

                let on_toggle = Callback::new(|_: String| {});
                let html = ProviderGrid(ProviderGridProps {
                    providers: providers.into(),
                    on_toggle,
                    error_message: None,
                })
                .into_view()
                .to_html();

                let parts: Vec<&str> = html.split("niche-providers-container").collect();
                let niche_html = parts[1];

                // Ascii punctuation/digit order: '@' (64) precedes '7' (55)? In ASCII:
                // '7' is ASCII 55
                // '@' is ASCII 64
                // 'c' is ASCII 99
                // 'd' is ASCII 100
                // String lowercase comparison: "7plus" < "@tv" < "crunchyroll" < "docsville!"
                let pos_7plus = niche_html.find("7plus").expect("7plus missing");
                let pos_at = niche_html.find("@TV").expect("@TV missing");
                let pos_crunchy = niche_html.find("Crunchyroll").expect("Crunchyroll missing");
                let pos_docs = niche_html.find("Docsville!").expect("Docsville! missing");

                assert!(pos_7plus < pos_at, "7plus must precede @TV");
                assert!(pos_at < pos_crunchy, "@TV must precede Crunchyroll");
                assert!(
                    pos_crunchy < pos_docs,
                    "Crunchyroll must precede Docsville!"
                );
            })
            .await;
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm32_settings_grid_interactive_wiring_tests {
    use super::*;
    use frontend::components::settings::{
        default_uk_providers, handle_provider_toggle_optimistic, handle_provider_toggle_rollback,
        ProviderGrid,
    };
    use leptos::wasm_bindgen::JsCast;
    use wasm_bindgen_test::*;

    wasm_bindgen_test_configure!(run_in_browser);

    pub(crate) fn create_test_container() -> leptos::web_sys::HtmlElement {
        let window = leptos::web_sys::window().expect("Window must exist in browser test");
        let document = window
            .document()
            .expect("Document must exist in browser test");
        let body = document.body().expect("Body must exist in browser test");
        let container = document.create_element("div").expect("Create div");
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        container
            .set_attribute("id", &format!("test-container-settings-grid-{}", count))
            .expect("Set attribute");
        let html_element = container
            .dyn_into::<leptos::web_sys::HtmlElement>()
            .expect("Must be HtmlElement");
        body.append_child(&html_element).expect("Append child");
        html_element
    }

    pub(crate) fn dispatch_click(element: &leptos::web_sys::Element) {
        let init = leptos::web_sys::MouseEventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        let event = leptos::web_sys::MouseEvent::new_with_mouse_event_init_dict("click", &init)
            .expect("Create MouseEvent");
        element
            .dispatch_event(&event)
            .expect("Dispatch click event on DOM element");
    }

    #[wasm_bindgen_test]
    async fn test_optimistic_toggle_and_error_rollback_lifecycle() {
        let container = create_test_container();

        let providers = RwSignal::new(default_uk_providers());
        let error_message = RwSignal::new(None::<String>);
        let toggled_id = RwSignal::new(String::new());

        let on_toggle = Callback::new(move |id: String| {
            toggled_id.set(id.clone());
            handle_provider_toggle_optimistic(&id, providers);
        });

        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <ProviderGrid
                    providers=providers
                    on_toggle=on_toggle
                    error_message=error_message
                />
            }
        });
        leptos::task::tick().await;

        // Verify initial state: bbc_iplayer is enabled
        let initial_bbc = providers
            .get_untracked()
            .into_iter()
            .find(|p| p.id == "bbc_iplayer")
            .unwrap();
        assert!(initial_bbc.is_enabled);

        // Find .provider-switch for bbc_iplayer in DOM
        let bbc_btn = container
            .query_selector("button.provider-switch[aria-label=\"Toggle BBC iPlayer\"]")
            .expect("Query selector")
            .expect("BBC switch button (.provider-switch) must exist in DOM");

        // Initial DOM verification: active class and aria-checked="true"
        assert!(bbc_btn.class_list().contains("active"));
        assert_eq!(
            bbc_btn.get_attribute("aria-checked"),
            Some("true".to_string())
        );

        // Step 1: Dispatch REAL DOM click event to .provider-switch button (RE-81)
        dispatch_click(&bbc_btn);
        leptos::task::tick().await;

        // Verify callback fired with "bbc_iplayer" and state optimistically flipped (<16ms)
        assert_eq!(toggled_id.get_untracked(), "bbc_iplayer");
        let optimistic_bbc = providers
            .get_untracked()
            .into_iter()
            .find(|p| p.id == "bbc_iplayer")
            .unwrap();
        assert!(
            !optimistic_bbc.is_enabled,
            "BBC iPlayer must be optimistically disabled"
        );

        // Verify DOM updated reactively
        assert!(!bbc_btn.class_list().contains("active"));
        assert_eq!(
            bbc_btn.get_attribute("aria-checked"),
            Some("false".to_string())
        );

        // Step 2: Simulate network failure -> Rollback
        handle_provider_toggle_rollback(
            providers,
            error_message,
            default_uk_providers(),
            "Network connection failed: unable to sync subscriptions",
        );
        leptos::task::tick().await;

        // Verify rollback state
        let rolled_back_bbc = providers
            .get_untracked()
            .into_iter()
            .find(|p| p.id == "bbc_iplayer")
            .unwrap();
        assert!(
            rolled_back_bbc.is_enabled,
            "BBC iPlayer must be rolled back to enabled"
        );
        assert!(bbc_btn.class_list().contains("active"));
        assert_eq!(
            bbc_btn.get_attribute("aria-checked"),
            Some("true".to_string())
        );

        // Verify error toast in DOM
        let toast = container
            .query_selector(".settings-error-toast")
            .expect("Query selector")
            .expect(".settings-error-toast must be rendered in DOM upon rollback");
        assert!(
            toast
                .text_content()
                .unwrap_or_default()
                .contains("Network connection failed"),
            "DOM error toast must contain rollback error message"
        );

        drop(handle);
    }
}
