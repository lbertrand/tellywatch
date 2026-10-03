use leptos::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
mod when_loading_default_providers {
    use frontend::components::settings::default_uk_providers;

    #[tokio::test]
    async fn test_default_uk_providers_contains_canonical_providers() {
        let providers = default_uk_providers();
        assert_eq!(providers.len(), 10);

        let ids: Vec<&str> = providers.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "bbc_iplayer",
                "itvx",
                "channel4",
                "sky_tv",
                "netflix_uk",
                "disney_plus_uk",
                "apple_tv_plus",
                "prime_video_uk",
                "now_tv",
                "paramount_plus"
            ]
        );

        let bbc = providers.iter().find(|p| p.id == "bbc_iplayer").unwrap();
        assert_eq!(bbc.name, "BBC iPlayer");
        assert_eq!(bbc.provider_type, "free_to_air");
        assert!(bbc.is_enabled);

        let netflix = providers.iter().find(|p| p.id == "netflix_uk").unwrap();
        assert_eq!(netflix.name, "Netflix UK");
        assert_eq!(netflix.provider_type, "subscription");
        assert!(netflix.is_enabled);

        let paramount = providers.iter().find(|p| p.id == "paramount_plus").unwrap();
        assert_eq!(paramount.name, "Paramount+");
        assert_eq!(paramount.provider_type, "subscription");
        assert!(paramount.is_enabled);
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

                // Initial state: netflix is enabled
                let initial_netflix = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "netflix_uk")
                    .unwrap();
                assert!(initial_netflix.is_enabled);

                // Step 1: Optimistic toggle (<16ms)
                let previous_state = handle_provider_toggle_optimistic("netflix_uk", providers);
                let optimistic_netflix = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "netflix_uk")
                    .unwrap();
                assert!(!optimistic_netflix.is_enabled);

                // Step 2: Simulate network failure -> Rollback!
                handle_provider_toggle_rollback(
                    providers,
                    error_message,
                    previous_state,
                    "Network connection failed: unable to sync subscriptions",
                );

                let rolled_back_netflix = providers
                    .get()
                    .into_iter()
                    .find(|p| p.id == "netflix_uk")
                    .unwrap();
                assert!(rolled_back_netflix.is_enabled);
                assert_eq!(
                    error_message.get(),
                    Some("Network connection failed: unable to sync subscriptions".to_string())
                );

                // Four-State Visual Verification: HTML must now render the error toast
                let on_toggle = Callback::new(|_| {});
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
                assert!(html.contains("Sync Now"));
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

                let updated = RwSignal::new(false);
                let on_update_tmdb_key = Callback::new(move |()| {
                    updated.set(true);
                });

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

                on_update_tmdb_key.run(());
                assert!(updated.get());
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
