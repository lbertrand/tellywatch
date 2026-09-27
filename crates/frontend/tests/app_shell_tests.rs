use any_spawner::Executor;
use frontend::components::header::{Header, HeaderProps};
use frontend::components::health_indicator::HealthIndicator;
use frontend::components::main_container::MainContainer;
use frontend::components::onboarding::OnboardingModal;
use frontend::components::sync_footer::SyncFooter;
use frontend::components::{
    create_app_callbacks, render_app_modal, render_app_tab_content, App, AppProps,
};
use leptos::prelude::*;

mod when_rendering_component_views {
    use super::*;

    #[test]
    fn renders_header_view_with_brand_and_tagline() {
        let html = Header(HeaderProps {
            active_tab: None,
            on_tab_select: None,
            on_open_settings: None,
            search_query: None,
            on_search: None,
        })
        .into_view()
        .to_html();
        assert!(
            html.contains("midnight-header"),
            "Header must render midnight-header class"
        );
        assert!(
            html.contains("tellywatch-logo.png"),
            "Header must render brand logo image"
        );
        assert!(
            html.contains("Local-First TV Series Tracker"),
            "Header must render TellyWatch tagline"
        );
        assert!(
            html.contains("Home"),
            "Header must render Home navigation tab"
        );
        assert!(
            html.contains("Watchlist"),
            "Header must render Watchlist navigation tab"
        );
        assert!(
            html.contains("settings-gear-btn") || html.contains("⚙️"),
            "Header must render settings gear button"
        );
        assert!(
            !html.contains("href=\"#schedule\""),
            "Header must strictly omit standalone schedule tab"
        );
        assert!(
            !html.contains("href=\"#settings\""),
            "Header must strictly omit standalone settings tab"
        );
        assert!(
            html.contains("search") || html.contains("Search"),
            "Header must render search input placeholder"
        );
    }

    #[test]
    fn renders_main_container_view_with_dashboard_hero() {
        let html = MainContainer().into_view().to_html();
        assert!(
            html.contains("midnight-main"),
            "MainContainer must render midnight-main class"
        );
        assert!(
            html.contains("welcome-hero") || html.contains("dashboard-hero"),
            "MainContainer must render welcome hero container"
        );
        assert!(
            html.contains("UK TV") || html.contains("TellyWatch"),
            "MainContainer must render welcome hero heading"
        );
        assert!(
            html.contains("local-first") || html.contains("Local-first"),
            "MainContainer must render description describing local-first UK TV tracking"
        );
    }

    #[tokio::test]
    async fn renders_health_indicator_fallback_view() {
        let _ = Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();
        let html = HealthIndicator().into_view().to_html();
        assert!(
            html.contains("health-indicator"),
            "HealthIndicator must render container div"
        );
        assert!(
            html.contains("badge-loading"),
            "HealthIndicator initial fallback must render loading badge"
        );
        assert!(
            html.contains("Checking health status..."),
            "HealthIndicator initial fallback must render loading text"
        );
    }

    #[tokio::test]
    async fn renders_sync_footer_view_with_health_indicator() {
        let _ = Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();
        let html = SyncFooter().into_view().to_html();
        assert!(
            html.contains("midnight-footer"),
            "SyncFooter must render footer element"
        );
        assert!(
            html.contains("Sync Status:"),
            "SyncFooter must render label"
        );
        assert!(
            html.contains("health-indicator"),
            "SyncFooter must contain embedded HealthIndicator"
        );
    }

    #[tokio::test]
    async fn renders_app_view_with_all_subcomponents() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();
                let html = App(AppProps {
                    initial_configured: None,
                    initial_show_settings: None,
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();
                assert!(
                    html.contains("app-shell"),
                    "App view must render app-shell wrapper"
                );
                assert!(
                    html.contains("midnight-header"),
                    "App view must render Header component"
                );
                assert!(
                    html.contains("midnight-main"),
                    "App view must render MainContainer component"
                );
                assert!(
                    html.contains("midnight-footer"),
                    "App view must render SyncFooter component"
                );
                assert!(
                    html.contains("onboarding-overlay"),
                    "App view must render OnboardingModal overlay when unconfigured"
                );
                assert!(
                    html.contains("onboarding-card"),
                    "App view must render OnboardingModal card when unconfigured"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn modal_blocks_dashboard_when_not_configured() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = App(AppProps {
                    initial_configured: Some(false),
                    initial_show_settings: None,
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("onboarding-overlay"),
                    "Modal overlay must be present blocking dashboard"
                );
                assert!(
                    html.contains("onboarding-card"),
                    "Modal card must be present blocking dashboard"
                );
                assert!(
                    html.contains("FIRST-RUN SETUP"),
                    "Setup badge must be visible in modal"
                );
                assert!(
                    !html.contains("onboarding-completed"),
                    "Completed marker must not be present when unconfigured"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn modal_dismisses_and_displays_dashboard_when_configured() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: None,
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(
                    !html.contains("onboarding-overlay"),
                    "Modal overlay must be dismissed when configured"
                );
                assert!(
                    !html.contains("onboarding-card"),
                    "Modal card must not be present when configured"
                );
                assert!(
                    html.contains("onboarding-completed"),
                    "Completed marker must be rendered when configured"
                );
                assert!(
                    html.contains("midnight-main"),
                    "Dashboard container must be rendered"
                );
                assert!(
                    html.contains("welcome-hero") || html.contains("dashboard-hero"),
                    "Dashboard hero must be accessible"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_reactively_dismisses_modal_and_unlocks_dashboard_when_key_is_configured() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(false);
                let on_configured_callback = Callback::new(move |()| {
                    is_configured.set(true);
                });

                let render_shell = move || {
                    view! {
                        <div class="app-shell">
                            <Header />
                            <MainContainer />
                            <SyncFooter />
                            {move || {
                                if !is_configured.get() {
                                    view! {
                                        <OnboardingModal on_configured=on_configured_callback />
                                    }.into_any()
                                } else {
                                    view! { <span class="onboarding-completed" /> }.into_any()
                                }
                            }}
                        </div>
                    }
                    .to_html()
                };

                let html_before = render_shell();
                assert!(
                    html_before.contains("onboarding-overlay"),
                    "Modal overlay must be visible and blocking before configuration"
                );
                assert!(
                    html_before.contains("onboarding-card"),
                    "Modal card must be visible before configuration"
                );
                assert!(
                    !html_before.contains("onboarding-completed"),
                    "Onboarding must not be marked completed before configuration"
                );

                // Trigger configuration completion callback
                on_configured_callback.run(());

                assert!(is_configured.get(), "is_configured signal must become true");

                let html_after = render_shell();
                assert!(
                    !html_after.contains("onboarding-overlay"),
                    "Modal overlay must be dismissed after valid key configuration"
                );
                assert!(
                    !html_after.contains("onboarding-card"),
                    "Modal card must not be present after valid key configuration"
                );
                assert!(
                    html_after.contains("onboarding-completed"),
                    "Completed marker must be rendered after configuration"
                );
                assert!(
                    html_after.contains("midnight-main"),
                    "Main dashboard container must be accessible"
                );
                assert!(
                    html_after.contains("welcome-hero") || html_after.contains("dashboard-hero"),
                    "Dashboard hero must be accessible to the user"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_modal_remains_open_when_not_configured() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = App(AppProps {
                    initial_configured: Some(false),
                    initial_show_settings: None,
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("onboarding-overlay"),
                    "Modal overlay must remain visible when unconfigured"
                );
                assert!(
                    !html.contains("onboarding-completed"),
                    "Onboarding must not be completed when unconfigured"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_mounts_schedule_view_container_when_active_tab_is_schedule() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("schedule".to_string()),
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("schedule-container"),
                    "App must mount schedule-container when active_tab is schedule"
                );
                assert!(
                    html.contains("Schedule"),
                    "App must display Schedule view content"
                );
                assert!(
                    !html.contains("welcome-hero"),
                    "Welcome hero must not be rendered when on schedule tab"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_mounts_watchlist_view_container_when_active_tab_is_watchlist() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("watchlist".to_string()),
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("watchlist-container"),
                    "App must mount watchlist-container when active_tab is watchlist"
                );
                assert!(
                    html.contains("Watchlist"),
                    "App must display Watchlist view content"
                );
                assert!(
                    !html.contains("welcome-hero"),
                    "Welcome hero must not be rendered when on watchlist tab"
                );
            })
            .await;
    }

    #[test]
    fn test_render_app_tab_content_all_variants() {
        let html_schedule = render_app_tab_content("schedule").into_view().to_html();
        assert!(html_schedule.contains("schedule-container"));

        let html_watchlist = render_app_tab_content("watchlist").into_view().to_html();
        assert!(html_watchlist.contains("watchlist-container"));

        let html_discover = render_app_tab_content("discover").into_view().to_html();
        assert!(html_discover.contains("welcome-hero"));

        let html_unknown = render_app_tab_content("unknown").into_view().to_html();
        assert!(html_unknown.contains("welcome-hero"));
    }

    #[tokio::test]
    async fn test_render_app_modal_all_variants() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let on_configured = Callback::new(|()| ());
                let on_close = Callback::new(|()| ());
                let on_settings_configured = Callback::new(|()| ());

                let html_unconfigured = render_app_modal(
                    false,
                    false,
                    on_configured,
                    on_close,
                    on_settings_configured,
                )
                .into_view()
                .to_html();
                assert!(html_unconfigured.contains("onboarding-overlay"));

                let html_settings =
                    render_app_modal(true, true, on_configured, on_close, on_settings_configured)
                        .into_view()
                        .to_html();
                assert!(html_settings.contains("settings-overlay"));

                let html_completed =
                    render_app_modal(true, false, on_configured, on_close, on_settings_configured)
                        .into_view()
                        .to_html();
                assert!(html_completed.contains("onboarding-completed"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_create_app_callbacks_all_invocations() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(false);
                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);

                let callbacks = create_app_callbacks(is_configured, active_tab, show_settings);
                callbacks.on_configured.run(());
                assert!(is_configured.get());

                callbacks.on_tab_select.run("schedule".to_string());
                assert_eq!(active_tab.get(), "schedule");

                callbacks.on_tab_select.run("watchlist".to_string());
                assert_eq!(active_tab.get(), "watchlist");

                callbacks.on_tab_select.run("settings".to_string());
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());

                callbacks.on_open_settings.run(());
                assert!(show_settings.get());

                callbacks.on_tab_select.run("discover".to_string());
                assert_eq!(active_tab.get(), "discover");

                callbacks.on_settings_close.run(());
                assert!(!show_settings.get());

                callbacks.on_settings_configured.run(());
                assert!(is_configured.get());
            })
            .await;
    }

    #[tokio::test]
    async fn test_nav_tab_full_conversions_and_display() {
        use frontend::components::header::NavTab;
        use std::str::FromStr;

        assert_eq!(NavTab::default(), NavTab::Home);
        assert_eq!(NavTab::Home.as_str(), "home");
        assert_eq!(NavTab::Discover.as_str(), "discover");
        assert_eq!(NavTab::Schedule.as_str(), "schedule");
        assert_eq!(NavTab::Watchlist.as_str(), "watchlist");
        assert_eq!(NavTab::Settings.as_str(), "settings");

        assert_eq!(NavTab::Home.display_name(), "Home");
        assert_eq!(NavTab::Discover.display_name(), "Discover");
        assert_eq!(NavTab::Schedule.display_name(), "Schedule");
        assert_eq!(NavTab::Watchlist.display_name(), "Watchlist");
        assert_eq!(NavTab::Settings.display_name(), "Settings");

        assert_eq!(NavTab::from_str("home"), NavTab::Home);
        assert_eq!(NavTab::from_str("discover"), NavTab::Discover);
        assert_eq!(NavTab::from_str("SCHEDULE"), NavTab::Schedule);
        assert_eq!(NavTab::from_str("Watchlist"), NavTab::Watchlist);
        assert_eq!(NavTab::from_str("SETTINGS"), NavTab::Settings);
        assert_eq!(NavTab::from_str("unknown_tab"), NavTab::Home);

        assert_eq!(<NavTab as FromStr>::from_str("home").unwrap(), NavTab::Home);
        assert_eq!(
            <NavTab as FromStr>::from_str("discover").unwrap(),
            NavTab::Discover
        );
        assert_eq!(
            <NavTab as FromStr>::from_str("schedule").unwrap(),
            NavTab::Schedule
        );
        assert_eq!(
            <NavTab as FromStr>::from_str("watchlist").unwrap(),
            NavTab::Watchlist
        );
        assert_eq!(
            <NavTab as FromStr>::from_str("settings").unwrap(),
            NavTab::Settings
        );

        assert_eq!(format!("{}", NavTab::Home), "home");
        assert_eq!(format!("{}", NavTab::Discover), "discover");
        assert_eq!(format!("{}", NavTab::Schedule), "schedule");
        assert_eq!(format!("{}", NavTab::Watchlist), "watchlist");
        assert_eq!(format!("{}", NavTab::Settings), "settings");
    }

    #[tokio::test]
    async fn test_header_components_and_handlers_exhaustive() {
        use frontend::components::header::{
            handle_tab_navigation, make_tab_click_handler, render_header_brand_section,
            render_header_search_section, render_nav_tab_link, IconMark, IconMarkProps,
        };

        let _ = Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let icon_html = IconMark(IconMarkProps {
            size: 32,
            class: "brand-icon".to_string(),
        })
        .into_view()
        .to_html();
        assert!(icon_html.contains("<svg"));
        assert!(icon_html.contains("width=\"32\""));

        let brand_html = render_header_brand_section().into_view().to_html();
        assert!(brand_html.contains("brand-container"));
        assert!(brand_html.contains("TELLY"));
        assert!(brand_html.contains("WATCH"));
        assert!(brand_html.contains("Local-First TV Series Tracker"));
        assert!(brand_html.contains("tellywatch-logo.png"));

        let search_html = render_header_search_section().into_view().to_html();
        assert!(search_html.contains("search-container"));

        let nav_active = render_nav_tab_link("discover", "Discover", true, |_| ())
            .into_view()
            .to_html();
        assert!(nav_active.contains("class=\"nav-tab active\""));

        let nav_inactive = render_nav_tab_link("schedule", "Schedule", false, |_| ())
            .into_view()
            .to_html();
        assert!(nav_inactive.contains("class=\"nav-tab\""));

        let tab_signal = RwSignal::new("discover".to_string());
        let callback_invoked = RwSignal::new(false);
        let tab_callback = Callback::new(move |_tab: String| callback_invoked.set(true));

        handle_tab_navigation("schedule", Some(tab_signal), Some(tab_callback));
        assert_eq!(tab_signal.get(), "schedule");
        assert!(callback_invoked.get());

        handle_tab_navigation("watchlist", Some(tab_signal), None);
        assert_eq!(tab_signal.get(), "watchlist");

        handle_tab_navigation("settings", None, Some(tab_callback));
        handle_tab_navigation("discover", None, None);

        let _handler = make_tab_click_handler("schedule", Some(tab_signal), Some(tab_callback));
    }

    #[tokio::test]
    async fn test_health_indicator_formatting_and_badges() {
        use frontend::components::health_indicator::{
            format_health_status, health_badge_class, render_health_badge,
        };
        use shared::models::{DbStatus, HealthResponse, HealthStatus};

        let _ = Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let ok_resp = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&ok_resp),
            "System Ready | Database Connected"
        );
        assert_eq!(health_badge_class(Some(&Ok(ok_resp.clone()))), "badge-ok");

        let degraded_resp = HealthResponse {
            status: HealthStatus::Degraded,
            database: DbStatus::Disconnected,
            version: "1.0.0".into(),
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&degraded_resp),
            "System Degraded | Database Disconnected"
        );
        assert_eq!(
            health_badge_class(Some(&Ok(degraded_resp))),
            "badge-degraded"
        );

        let down_resp = HealthResponse {
            status: HealthStatus::Down,
            database: DbStatus::Error("DB crashed".into()),
            version: "1.0.0".into(),
            uptime_seconds: 0,
        };
        assert_eq!(
            format_health_status(&down_resp),
            "System Down | Database Error: DB crashed"
        );
        assert_eq!(health_badge_class(Some(&Ok(down_resp))), "badge-error");

        assert_eq!(health_badge_class(None), "badge-loading");
        assert_eq!(
            health_badge_class(Some(&Err("Network error".into()))),
            "badge-error"
        );

        let badge_ok_html = render_health_badge(&Ok(ok_resp)).into_view().to_html();
        assert!(badge_ok_html.contains("badge-ok"));

        let badge_err_html = render_health_badge(&Err("Timeout".to_string()))
            .into_view()
            .to_html();
        assert!(badge_err_html.contains("badge-error"));
    }

    #[tokio::test]
    async fn test_settings_handlers_and_view_variations() {
        use frontend::components::settings::handlers::{
            handle_backdrop_click_target, handle_close_click,
        };
        use frontend::components::settings::view::{SettingsModalView, SettingsModalViewProps};

        let _ = Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let closed = RwSignal::new(false);
        let close_callback = Callback::new(move |()| closed.set(true));

        handle_backdrop_click_target(true, false, Some(close_callback));
        assert!(closed.get());

        closed.set(false);
        handle_backdrop_click_target(true, true, Some(close_callback));
        assert!(!closed.get());

        handle_backdrop_click_target(false, false, Some(close_callback));
        assert!(!closed.get());

        handle_backdrop_click_target(true, false, None);

        closed.set(false);
        handle_close_click(Some(close_callback));
        assert!(closed.get());
        handle_close_click(None);

        let api_key = RwSignal::new("valid_test_key".to_string());
        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);

        let html = SettingsModalView(SettingsModalViewProps {
            api_key,
            is_submitting,
            error_message,
            on_submit: None,
            on_close: Some(close_callback),
            total_shows: None,
            last_synced_at: None,
            sync_outcome: None,
            is_syncing: None,
            sync_error: None,
            on_sync_now: None,
            providers: None,
            on_provider_toggle: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("settings-overlay"));
        assert!(html.contains("settings-card"));
        assert!(html.contains("TMDB Configuration"));
    }

    #[tokio::test]
    async fn test_onboarding_view_and_error_formatting() {
        use frontend::components::onboarding::{
            format_onboarding_error, OnboardingModalView, OnboardingModalViewProps,
        };

        let _ = Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        assert_eq!(
            format_onboarding_error(Some(400), None),
            "Invalid TMDB API key, please verify"
        );
        assert_eq!(
            format_onboarding_error(Some(504), None),
            "TMDB validation timed out, please try again"
        );
        assert_eq!(
            format_onboarding_error(Some(502), None),
            "TMDB validation service error, please try again later"
        );
        assert_eq!(
            format_onboarding_error(Some(401), None),
            "Failed to validate TMDB API key (HTTP 401)"
        );
        assert_eq!(
            format_onboarding_error(None, None),
            "Network error during validation, please check your connection"
        );
        assert_eq!(
            format_onboarding_error(None, Some("Custom error")),
            "Custom error"
        );

        let api_key = RwSignal::new("test_onboarding_key".to_string());
        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);

        let html = OnboardingModalView(OnboardingModalViewProps {
            api_key,
            is_submitting,
            error_message,
            step: None,
            providers: None,
            on_submit: None,
            on_next_step: None,
            on_prev_step: None,
            on_skip: None,
            on_provider_toggle: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("onboarding-overlay"));
        assert!(html.contains("FIRST-RUN SETUP"));
    }

    #[tokio::test]
    async fn test_app_shell_driver_all_navigation_routes() {
        use frontend::components::AppInteractiveDriver;

        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver = AppInteractiveDriver::new(true, false, "discover");
                assert_eq!(driver.active_tab.get(), "discover");

                driver.select_tab("schedule");
                assert_eq!(driver.active_tab.get(), "schedule");

                driver.select_tab("watchlist");
                assert_eq!(driver.active_tab.get(), "watchlist");

                driver.select_tab("settings");
                assert_eq!(driver.active_tab.get(), "settings");

                driver.select_tab("#discover");
                assert_eq!(driver.active_tab.get(), "discover");

                driver.select_tab("a[href=\"#schedule\"]");
                assert_eq!(driver.active_tab.get(), "schedule");

                driver.select_tab("a[href=\"#watchlist\"]");
                assert_eq!(driver.active_tab.get(), "watchlist");

                driver.select_tab("a[href=\"#settings\"]");
                assert_eq!(driver.active_tab.get(), "settings");

                driver.select_tab("unknown_fallback_route");
                assert_eq!(driver.active_tab.get(), "discover");

                let html = driver.render();
                assert!(html.contains("app-shell"));

                driver.dispatch_settings_close();
                assert!(!driver.show_settings.get());

                driver.dispatch_configured();
                assert!(driver.is_configured.get());
            })
            .await;
    }

    #[test]
    fn test_nav_tab_all_variants_and_conversions() {
        use frontend::components::header::NavTab;

        assert_eq!(NavTab::Home.as_str(), "home");
        assert_eq!(NavTab::Discover.as_str(), "discover");
        assert_eq!(NavTab::Schedule.as_str(), "schedule");
        assert_eq!(NavTab::Watchlist.as_str(), "watchlist");
        assert_eq!(NavTab::Settings.as_str(), "settings");

        assert_eq!(NavTab::Home.display_name(), "Home");
        assert_eq!(NavTab::Discover.display_name(), "Discover");
        assert_eq!(NavTab::Schedule.display_name(), "Schedule");
        assert_eq!(NavTab::Watchlist.display_name(), "Watchlist");
        assert_eq!(NavTab::Settings.display_name(), "Settings");

        assert_eq!(NavTab::from_str("SCHEDULE"), NavTab::Schedule);
        assert_eq!(NavTab::from_str("Watchlist"), NavTab::Watchlist);
        assert_eq!(NavTab::from_str("settings"), NavTab::Settings);
        assert_eq!(NavTab::from_str("anything_else"), NavTab::Home);

        assert_eq!(
            <NavTab as std::str::FromStr>::from_str("schedule").unwrap(),
            NavTab::Schedule
        );
        assert_eq!(format!("{}", NavTab::Schedule), "schedule");

        let default_tab = NavTab::default();
        assert_eq!(default_tab, NavTab::Home);
        let cloned_tab = default_tab;
        assert_eq!(cloned_tab, NavTab::Home);
        assert_eq!(format!("{cloned_tab:?}"), "Home");
    }

    #[test]
    fn test_health_indicator_formatting_all_combinations() {
        use frontend::components::health_indicator::{
            format_health_status, health_badge_class, render_health_badge,
        };
        use shared::models::{DbStatus, HealthResponse, HealthStatus};

        let health_ok = HealthResponse {
            status: HealthStatus::Ok,
            version: "0.1.0".to_string(),
            database: DbStatus::Connected,
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&health_ok),
            "System Ready | Database Connected"
        );
        assert_eq!(health_badge_class(Some(&Ok(health_ok.clone()))), "badge-ok");

        let health_degraded_disconnected = HealthResponse {
            status: HealthStatus::Degraded,
            version: "0.1.0".to_string(),
            database: DbStatus::Disconnected,
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&health_degraded_disconnected),
            "System Degraded | Database Disconnected"
        );
        assert_eq!(
            health_badge_class(Some(&Ok(health_degraded_disconnected))),
            "badge-degraded"
        );

        let health_down_error = HealthResponse {
            status: HealthStatus::Down,
            version: "0.1.0".to_string(),
            database: DbStatus::Error("disk full".into()),
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&health_down_error),
            "System Down | Database Error: disk full"
        );
        assert_eq!(
            health_badge_class(Some(&Ok(health_down_error))),
            "badge-error"
        );

        let health_ok_disconnected = HealthResponse {
            status: HealthStatus::Ok,
            version: "0.1.0".to_string(),
            database: DbStatus::Disconnected,
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&health_ok_disconnected),
            "System Degraded | Database Disconnected"
        );

        let health_ok_error = HealthResponse {
            status: HealthStatus::Ok,
            version: "0.1.0".to_string(),
            database: DbStatus::Error("lock timeout".into()),
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&health_ok_error),
            "System Degraded | Database Error: lock timeout"
        );

        let health_fallback = HealthResponse {
            status: HealthStatus::Down,
            version: "0.1.0".to_string(),
            database: DbStatus::Connected,
            uptime_seconds: 100,
        };
        assert!(
            format_health_status(&health_fallback).contains("Status: Down | Database: Connected")
        );

        assert_eq!(health_badge_class(None), "badge-loading");
        assert_eq!(
            health_badge_class(Some(&Err("network failed".into()))),
            "badge-error"
        );

        let badge_ok_html = render_health_badge(&Ok(health_ok)).into_view().to_html();
        assert!(badge_ok_html.contains("badge-ok"));
        assert!(badge_ok_html.contains("System Ready"));

        let badge_err_html = render_health_badge(&Err("connection refused".into()))
            .into_view()
            .to_html();
        assert!(badge_err_html.contains("badge-error"));
        assert!(badge_err_html.contains("Disconnected | connection refused"));
    }

    #[test]
    fn test_header_render_helpers() {
        use frontend::components::header::{
            handle_tab_navigation, render_header_brand_section, render_header_search_section,
            render_nav_tab_link, IconMark, IconMarkProps,
        };

        let brand_html = render_header_brand_section().into_view().to_html();
        assert!(brand_html.contains("brand-container"));
        assert!(brand_html.contains("TELLY"));
        assert!(brand_html.contains("WATCH"));
        assert!(brand_html.contains("Local-First TV Series Tracker"));
        assert!(brand_html.contains("tellywatch-logo.png"));

        let search_html = render_header_search_section().into_view().to_html();
        assert!(search_html.contains("search-container"));
        assert!(search_html.contains("Search UK TV shows"));

        let nav_link_html = render_nav_tab_link("schedule", "Schedule", true, |_| {})
            .into_view()
            .to_html();
        assert!(nav_link_html.contains("href=\"#schedule\""));
        assert!(nav_link_html.contains("nav-tab active"));
        assert!(nav_link_html.contains("Schedule"));

        let icon_html = IconMark(IconMarkProps {
            size: 48,
            class: "custom-brand-icon".to_string(),
        })
        .into_view()
        .to_html();
        assert!(icon_html.contains("width=\"48\""));
        assert!(icon_html.contains("custom-brand-icon"));

        handle_tab_navigation("discover", None, None);
    }

    #[test]
    fn test_app_callbacks_execution() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_configured = RwSignal::new(false);
        let active_tab = RwSignal::new("discover".to_string());
        let show_settings = RwSignal::new(false);

        let callbacks =
            frontend::components::create_app_callbacks(is_configured, active_tab, show_settings);

        callbacks.on_tab_select.run("settings".to_string());
        assert_eq!(active_tab.get(), "settings");
        assert!(!show_settings.get());

        callbacks.on_open_settings.run(());
        assert!(show_settings.get());

        callbacks.on_settings_close.run(());
        assert!(!show_settings.get());
        assert_eq!(active_tab.get(), "settings");

        callbacks.on_configured.run(());
        assert!(is_configured.get());

        is_configured.set(false);
        callbacks.on_settings_configured.run(());
        assert!(is_configured.get());
    }

    #[test]
    fn test_header_tab_rendering() {
        use frontend::components::header::{Header, HeaderProps};
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        for tab_name in ["home", "watchlist"] {
            let tab = RwSignal::new(tab_name.to_string());
            let html = Header(HeaderProps {
                active_tab: Some(tab),
                on_tab_select: None,
                on_open_settings: None,
                search_query: None,
                on_search: None,
            })
            .into_view()
            .to_html();
            assert!(html.contains(&format!("href=\"#{tab_name}\" class=\"nav-tab active\"")));
        }
    }

    #[test]
    fn test_render_app_modal_variants() {
        use frontend::components::render_app_modal;
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let noop_callback = Callback::new(|()| {});
        let onboarding_html =
            render_app_modal(false, false, noop_callback, noop_callback, noop_callback)
                .into_view()
                .to_html();
        assert!(onboarding_html.contains("onboarding-overlay"));

        let settings_html =
            render_app_modal(true, true, noop_callback, noop_callback, noop_callback)
                .into_view()
                .to_html();
        assert!(settings_html.contains("settings-overlay"));

        let completed_html =
            render_app_modal(true, false, noop_callback, noop_callback, noop_callback)
                .into_view()
                .to_html();
        assert!(completed_html.contains("onboarding-completed"));
    }

    #[test]
    fn test_render_app_tab_content_variants() {
        use frontend::components::render_app_tab_content;

        let schedule_html = render_app_tab_content("schedule").into_view().to_html();
        assert!(schedule_html.contains("schedule-container"));

        let watchlist_html = render_app_tab_content("watchlist").into_view().to_html();
        assert!(watchlist_html.contains("watchlist-container"));

        let default_html = render_app_tab_content("discover").into_view().to_html();
        assert!(default_html.contains("midnight-main"));
    }

    #[test]
    fn test_render_nav_tab_link_active_and_inactive_states() {
        use frontend::components::header::render_nav_tab_link;

        let active_html = render_nav_tab_link("schedule", "Schedule", true, |_| ())
            .into_view()
            .to_html();
        assert!(active_html.contains("nav-tab active"));
        assert!(active_html.contains("href=\"#schedule\""));
        assert!(active_html.contains("Schedule"));

        let inactive_html = render_nav_tab_link("discover", "Discover", false, |_| ())
            .into_view()
            .to_html();
        assert!(inactive_html.contains("nav-tab"));
        assert!(!inactive_html.contains("nav-tab active"));
        assert!(inactive_html.contains("href=\"#discover\""));
    }

    #[test]
    fn test_render_header_brand_and_search_elements() {
        use frontend::components::header::{
            render_header_brand_section, render_header_search_section,
        };

        let brand_html = render_header_brand_section().into_view().to_html();
        assert!(brand_html.contains("brand-container"));
        assert!(brand_html.contains("TELLY"));
        assert!(brand_html.contains("WATCH"));
        assert!(brand_html.contains("Local-First TV Series Tracker"));
        assert!(brand_html.contains("tellywatch-logo.png"));

        let search_html = render_header_search_section().into_view().to_html();
        assert!(search_html.contains("search-container"));
        assert!(search_html.contains("search-input"));
    }
}

mod when_testing_app_interactive_driver_and_hash_sync {
    use super::*;
    use frontend::components::{
        get_current_url_hash, handle_app_configured, handle_app_hash_change,
        handle_app_settings_close, handle_app_tab_select, parse_tab_from_hash,
        set_simulated_url_hash, AppInteractiveDriver,
    };

    #[test]
    fn test_handle_app_tab_select_and_settings() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let show_settings = RwSignal::new(false);

        handle_app_tab_select("schedule".to_string(), active_tab, show_settings);
        assert_eq!(active_tab.get(), "schedule");
        assert!(!show_settings.get());

        handle_app_tab_select("settings".to_string(), active_tab, show_settings);
        assert_eq!(active_tab.get(), "settings");
        assert!(!show_settings.get());

        show_settings.set(true);
        handle_app_settings_close(active_tab, show_settings);
        assert!(!show_settings.get());
        assert_eq!(active_tab.get(), "settings");
    }

    #[test]
    fn test_handle_app_configured_state() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_configured = RwSignal::new(false);
        handle_app_configured(is_configured);
        assert!(is_configured.get());
    }

    #[tokio::test]
    async fn test_app_interactive_driver_lifecycle() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver = AppInteractiveDriver::new(false, false, "discover");
                assert_eq!(driver.active_tab.get(), "discover");
                assert!(!driver.is_configured.get());

                driver.select_tab("schedule");
                assert_eq!(driver.active_tab.get(), "schedule");

                driver.select_tab("watchlist");
                assert_eq!(driver.active_tab.get(), "watchlist");

                driver.select_tab("settings");
                assert_eq!(driver.active_tab.get(), "settings");
                assert!(!driver.show_settings.get());

                driver.trigger_update_tmdb_key();
                assert!(driver.show_settings.get());

                driver.dispatch_settings_close();
                assert!(!driver.show_settings.get());
                assert_eq!(driver.active_tab.get(), "settings");

                driver.dispatch_configured();
                assert!(driver.is_configured.get());

                let rendered_html = driver.render();
                assert!(rendered_html.contains("app-shell"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_component_renders_and_wires_callbacks() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(true);
                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);

                let callbacks = create_app_callbacks(is_configured, active_tab, show_settings);
                callbacks.on_tab_select.run("schedule".to_string());
                assert_eq!(active_tab.get(), "schedule");

                callbacks.on_tab_select.run("settings".to_string());
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());

                callbacks.on_open_settings.run(());
                assert!(show_settings.get());

                callbacks.on_tab_select.run("schedule".to_string());
                assert_eq!(active_tab.get(), "schedule");

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("schedule".to_string()),
                    active_tab: Some(active_tab),
                    show_settings: Some(show_settings),
                    is_configured: Some(is_configured),
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("schedule-container"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_url_hash_synchronization_and_direct_navigation() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                // 1. Parsing variations
                assert_eq!(parse_tab_from_hash("#schedule"), "schedule");
                assert_eq!(parse_tab_from_hash("#/schedule"), "schedule");
                assert_eq!(parse_tab_from_hash("watchlist"), "watchlist");
                assert_eq!(parse_tab_from_hash("#settings"), "settings");
                assert_eq!(parse_tab_from_hash("#"), "discover");
                assert_eq!(parse_tab_from_hash(""), "discover");
                assert_eq!(parse_tab_from_hash("#unknown"), "discover");

                // 2. Synchronization on tab selection
                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);

                handle_app_tab_select("schedule".to_string(), active_tab, show_settings);
                assert_eq!(active_tab.get(), "schedule");
                assert_eq!(get_current_url_hash(), Some("schedule".to_string()));

                handle_app_tab_select("watchlist".to_string(), active_tab, show_settings);
                assert_eq!(active_tab.get(), "watchlist");
                assert_eq!(get_current_url_hash(), Some("watchlist".to_string()));

                // 3. Settings tab selection does not open modal
                handle_app_tab_select("settings".to_string(), active_tab, show_settings);
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());
                assert_eq!(get_current_url_hash(), Some("settings".to_string()));

                show_settings.set(true);
                handle_app_settings_close(active_tab, show_settings);
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());

                // 4. hashchange event handling
                handle_app_hash_change("#schedule", active_tab, show_settings);
                assert_eq!(active_tab.get(), "schedule");
                assert!(!show_settings.get());

                handle_app_hash_change("#settings", active_tab, show_settings);
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());

                handle_app_hash_change("#discover", active_tab, show_settings);
                assert_eq!(active_tab.get(), "discover");
                assert!(!show_settings.get());

                // 5. Direct navigation on App mount
                set_simulated_url_hash("#schedule");
                let html_direct = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();
                assert!(
                    html_direct.contains("schedule-container"),
                    "Direct navigation to #schedule must mount schedule-container"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_shell_interactive_search_wiring() {
        use frontend::components::AppInteractiveDriver;

        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver = AppInteractiveDriver::new(true, false, "discover");
                assert_eq!(driver.current_search_query(), "");
                assert_eq!(driver.search_query.get(), "");

                driver.dispatch_search("Sherlock");
                assert_eq!(driver.current_search_query(), "Sherlock");
                assert_eq!(driver.search_query.get(), "Sherlock");

                let html = driver.render();
                assert!(
                    html.contains("search-input"),
                    "App rendered view must contain search input"
                );
                assert!(
                    html.contains("Sherlock"),
                    "App rendered view must contain updated search query in search input"
                );
            })
            .await;
    }
}
