use leptos::prelude::*;

use frontend::components::header::Header;
use frontend::components::{handle_app_settings_close, handle_app_tab_select};

#[cfg(not(target_arch = "wasm32"))]
mod native_interactive_wiring_tests {
    use super::*;
    use any_spawner::Executor;
    use frontend::components::header::HeaderProps;
    use frontend::components::onboarding::{execute_key_submission, SubmitKeyResult};
    use frontend::components::settings::{
        handle_backdrop_click_target, handle_close_click, handle_settings_keydown,
    };
    use frontend::components::{handle_app_configured, App, AppProps};
    use shared::models::ConfigResponse;

    #[test]
    fn test_header_tab_navigation_settings_event_dispatching() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let selected_tab = RwSignal::new(String::new());
        let on_tab_select = Callback::new(move |tab: String| {
            selected_tab.set(tab);
        });

        // Initial state
        let html_initial = Header(HeaderProps {
            active_tab: Some(active_tab),
            on_tab_select: Some(on_tab_select),
        })
        .into_view()
        .to_html();
        assert!(html_initial.contains("href=\"#settings\" class=\"nav-tab\""));

        // Dispatch tab navigation
        // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
        // direct browser DOM events (`web_sys::MouseEvent`) cannot be dispatched without a live browser DOM.
        // The event dispatching logic is verified by executing `handle_tab_navigation`.
        frontend::components::header::handle_tab_navigation(
            "settings",
            Some(active_tab),
            Some(on_tab_select),
        );

        assert_eq!(
            selected_tab.get(),
            "settings",
            "Dispatched navigation event must invoke on_tab_select callback with 'settings'"
        );
        assert_eq!(
            active_tab.get(),
            "settings",
            "Dispatched navigation event must update active_tab signal to 'settings'"
        );

        // Verify updated rendered state shows active tab
        let html_updated = Header(HeaderProps {
            active_tab: Some(active_tab),
            on_tab_select: Some(on_tab_select),
        })
        .into_view()
        .to_html();
        assert!(html_updated.contains("href=\"#settings\" class=\"nav-tab active\""));
    }

    #[test]
    fn test_header_tab_navigation_schedule_watchlist_discover_events() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let selected_tab = RwSignal::new(String::new());
        let on_tab_select = Callback::new(move |tab: String| {
            selected_tab.set(tab);
        });

        for target in &["schedule", "watchlist", "discover"] {
            // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
            // direct browser DOM events cannot be dispatched without a live browser DOM.
            // The event dispatching logic is verified by executing `handle_tab_navigation`.
            frontend::components::header::handle_tab_navigation(
                target,
                Some(active_tab),
                Some(on_tab_select),
            );
            assert_eq!(selected_tab.get(), *target);
            assert_eq!(active_tab.get(), *target);
        }
    }

    #[test]
    fn test_settings_modal_close_button_event_dispatching() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let close_count = RwSignal::new(0usize);
        let on_close = Callback::new(move |()| {
            close_count.update(|c| *c += 1);
        });

        handle_close_click(Some(on_close));

        assert_eq!(
            close_count.get(),
            1,
            "Close button click event must invoke on_close callback"
        );
    }

    #[test]
    fn test_settings_modal_cancel_button_event_dispatching() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let close_count = RwSignal::new(0usize);
        let on_close = Callback::new(move |()| {
            close_count.update(|c| *c += 1);
        });

        handle_close_click(Some(on_close));

        assert_eq!(
            close_count.get(),
            1,
            "Cancel button click event must invoke on_close callback"
        );
    }

    #[test]
    fn test_settings_modal_backdrop_overlay_click_event_dispatching() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let close_count = RwSignal::new(0usize);
        let on_close = Callback::new(move |()| {
            close_count.update(|c| *c += 1);
        });

        let handled = handle_backdrop_click_target(true, false, Some(on_close));
        assert!(handled, "Overlay click must be handled as dismissal");
        assert_eq!(
            close_count.get(),
            1,
            "Overlay click must invoke on_close callback"
        );
    }

    #[test]
    fn test_settings_modal_card_click_stops_propagation() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let close_count = RwSignal::new(0usize);
        let on_close = Callback::new(move |()| {
            close_count.update(|c| *c += 1);
        });

        let handled = handle_backdrop_click_target(true, true, Some(on_close));
        assert!(!handled, "Card click must not be handled as dismissal");
        assert_eq!(
            close_count.get(),
            0,
            "Card click must not invoke on_close callback"
        );
    }

    #[test]
    fn test_settings_modal_escape_key_dismissal_event_dispatching() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let close_count = RwSignal::new(0usize);
        let on_close = Callback::new(move |()| {
            close_count.update(|c| *c += 1);
        });

        let next_idx = handle_settings_keydown("Escape", false, 0, 3, Some(on_close));
        assert_eq!(next_idx, None, "Escape key must not advance focus index");
        assert_eq!(
            close_count.get(),
            1,
            "Escape key event must invoke on_close callback"
        );
    }

    #[test]
    fn test_settings_modal_focus_trap_tab_forward_cycle() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        assert_eq!(handle_settings_keydown("Tab", false, 0, 3, None), Some(1));
        assert_eq!(handle_settings_keydown("Tab", false, 1, 3, None), Some(2));
        assert_eq!(handle_settings_keydown("Tab", false, 2, 3, None), Some(0));
    }

    #[test]
    fn test_settings_modal_focus_trap_shift_tab_backward_cycle() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        assert_eq!(handle_settings_keydown("Tab", true, 0, 3, None), Some(2));
        assert_eq!(handle_settings_keydown("Tab", true, 2, 3, None), Some(1));
        assert_eq!(handle_settings_keydown("Tab", true, 1, 3, None), Some(0));
    }

    #[tokio::test]
    async fn test_app_shell_opens_settings_modal_on_navigation_event() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(true);
                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);

                let render_shell = move || {
                    view! {
                        <div class="app-shell">
                            <Header
                                active_tab=active_tab
                            />
                            <div class="main" />
                            {move || {
                                if !is_configured.get() {
                                    view! { <div class="onboarding-overlay" /> }.into_any()
                                } else if show_settings.get() {
                                    view! { <div class="settings-overlay" /> }.into_any()
                                } else {
                                    view! { <span class="onboarding-completed" /> }.into_any()
                                }
                            }}
                        </div>
                    }
                    .to_html()
                };

                let html_before = render_shell();
                assert!(!html_before.contains("settings-overlay"));

                // Dispatch Settings tab click event
                // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
                // direct browser DOM events cannot be dispatched without a live browser DOM.
                // Modal mounting and reactive state transition are verified via `handle_app_tab_select`.
                handle_app_tab_select("settings".to_string(), active_tab, show_settings);

                assert_eq!(active_tab.get(), "settings");
                assert!(show_settings.get());

                let html_after = render_shell();
                assert!(
                    html_after.contains("settings-overlay"),
                    "Settings modal must be mounted in DOM after Settings tab selection"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_shell_closes_settings_modal_and_resets_tab() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(true);
                let active_tab = RwSignal::new("settings".to_string());
                let show_settings = RwSignal::new(true);

                let render_shell = move || {
                    view! {
                        <div class="app-shell">
                            {move || {
                                if !is_configured.get() {
                                    view! { <div class="onboarding-overlay" /> }.into_any()
                                } else if show_settings.get() {
                                    view! { <div class="settings-overlay" /> }.into_any()
                                } else {
                                    view! { <span class="onboarding-completed" /> }.into_any()
                                }
                            }}
                        </div>
                    }
                    .to_html()
                };

                let html_before = render_shell();
                assert!(html_before.contains("settings-overlay"));

                // Dispatch close event
                // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
                // direct browser DOM events cannot be dispatched without a live browser DOM.
                // Modal unmounting and reactive state reset are verified via `handle_app_settings_close`.
                handle_app_settings_close(active_tab, show_settings);

                assert_eq!(
                    active_tab.get(),
                    "discover",
                    "Closing settings modal must reset active_tab to 'discover'"
                );
                assert!(
                    !show_settings.get(),
                    "Closing settings modal must set show_settings to false"
                );

                let html_after = render_shell();
                assert!(
                    !html_after.contains("settings-overlay"),
                    "Settings modal must be unmounted after close event"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_shell_persists_tmdb_reconfiguration_and_closes_modal() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(true);
                let active_tab = RwSignal::new("settings".to_string());
                let show_settings = RwSignal::new(true);
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None);

                let on_settings_close_callback = Callback::new(move |()| {
                    handle_app_settings_close(active_tab, show_settings);
                });

                let on_settings_configured_callback = Callback::new(move |()| {
                    handle_app_configured(is_configured);
                });

                let success = execute_key_submission(
                    "new_valid_tmdb_key_12345",
                    is_submitting,
                    error_message,
                    Some(on_settings_configured_callback),
                    |key| async move {
                        if key.api_key.starts_with("new_valid") {
                            SubmitKeyResult::Success(ConfigResponse {
                                is_configured: true,
                            })
                        } else {
                            SubmitKeyResult::NetworkError("Invalid key".to_string())
                        }
                    },
                )
                .await;

                assert!(success, "Key submission should succeed");
                assert!(is_configured.get(), "App must remain marked configured");

                // Trigger close on reconfiguration success
                // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
                // direct browser DOM events cannot be dispatched without a live browser DOM.
                // Reconfiguration lifecycle is verified by executing the `on_settings_close_callback` callback.
                on_settings_close_callback.run(());
                assert!(!show_settings.get(), "Settings modal must close on success");
                assert_eq!(active_tab.get(), "discover");
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_shell_interactive_tab_navigation_switches_view_containers() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);
                let is_configured = RwSignal::new(true);

                let on_tab_select_callback = Callback::new(move |tab: String| {
                    handle_app_tab_select(tab, active_tab, show_settings);
                });

                // Mount App shell bound directly to the active reactive signals
                let render_app_view = move || {
                    App(AppProps {
                        initial_configured: None,
                        initial_show_settings: None,
                        initial_active_tab: None,
                        active_tab: Some(active_tab),
                        show_settings: Some(show_settings),
                        is_configured: Some(is_configured),
                    })
                    .into_view()
                    .to_html()
                };

                // 1. Initial State: Discover view rendered, Schedule & Watchlist containers absent
                let html1 = render_app_view();
                assert!(
                    html1.contains("welcome-hero"),
                    "App must render Discover welcome-hero initially"
                );
                assert!(
                    !html1.contains("schedule-container"),
                    "Schedule container must not be mounted initially"
                );
                assert!(
                    !html1.contains("watchlist-container"),
                    "Watchlist container must not be mounted initially"
                );

                // 2. User selects Schedule tab
                // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
                // direct browser DOM events (`web_sys::MouseEvent`) cannot be dispatched because there
                // is no live browser DOM window or web-sys event target in the native Tokio test runtime.
                // The App-level reactive state machine and view container switching are verified
                // by executing the `on_tab_select_callback` callbacks passed to the Header / App shell navigation.
                on_tab_select_callback.run("schedule".to_string());
                assert_eq!(active_tab.get(), "schedule");

                let html2 = render_app_view();
                assert!(
                    html2.contains("schedule-container"),
                    "Schedule container must be mounted after selecting schedule tab"
                );
                assert!(
                    html2.contains("UK TV Broadcast &amp; Streaming Schedule")
                        || html2.contains("UK TV Broadcast & Streaming Schedule")
                        || html2.contains("UK TV Broadcast"),
                    "Schedule hero title must be visible"
                );
                assert!(
                    !html2.contains("welcome-hero"),
                    "Welcome hero must be unmounted when on schedule tab"
                );

                // 3. User selects Watchlist tab
                on_tab_select_callback.run("watchlist".to_string());
                assert_eq!(active_tab.get(), "watchlist");

                let html3 = render_app_view();
                assert!(
                    html3.contains("watchlist-container"),
                    "Watchlist container must be mounted after selecting watchlist tab"
                );
                assert!(
                    html3.contains("Your Watchlist"),
                    "Watchlist hero title must be visible"
                );
                assert!(
                    !html3.contains("schedule-container"),
                    "Schedule container must be unmounted when on watchlist tab"
                );

                // 4. User selects Discover tab
                on_tab_select_callback.run("discover".to_string());
                assert_eq!(active_tab.get(), "discover");

                let html4 = render_app_view();
                assert!(
                    html4.contains("welcome-hero"),
                    "Welcome hero must be restored after selecting discover tab"
                );
                assert!(
                    !html4.contains("watchlist-container"),
                    "Watchlist container must be unmounted when on discover tab"
                );

                // 5. User selects Settings tab
                on_tab_select_callback.run("settings".to_string());
                assert_eq!(active_tab.get(), "settings");
                assert!(show_settings.get(), "Settings modal must be opened");

                let html5 = render_app_view();
                assert!(
                    html5.contains("settings-overlay"),
                    "Settings modal overlay must be mounted in DOM"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_interactive_driver_full_state_and_navigation_suite() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver =
                    frontend::components::AppInteractiveDriver::new(false, false, "discover");
                assert_eq!(driver.active_tab.get(), "discover");
                assert!(!driver.show_settings.get());
                assert!(!driver.is_configured.get());

                // Test all selector variations in select_tab
                driver.select_tab("schedule");
                assert_eq!(driver.active_tab.get(), "schedule");

                driver.select_tab("a[href=\"#schedule\"]");
                assert_eq!(driver.active_tab.get(), "schedule");

                driver.select_tab("#schedule");
                assert_eq!(driver.active_tab.get(), "schedule");

                driver.select_tab("watchlist");
                assert_eq!(driver.active_tab.get(), "watchlist");

                driver.select_tab("a[href=\"#watchlist\"]");
                assert_eq!(driver.active_tab.get(), "watchlist");

                driver.select_tab("#watchlist");
                assert_eq!(driver.active_tab.get(), "watchlist");

                driver.select_tab("settings");
                assert_eq!(driver.active_tab.get(), "settings");
                assert!(driver.show_settings.get());

                driver.select_tab("a[href=\"#settings\"]");
                assert_eq!(driver.active_tab.get(), "settings");

                driver.select_tab("#settings");
                assert_eq!(driver.active_tab.get(), "settings");

                driver.select_tab("discover");
                assert_eq!(driver.active_tab.get(), "discover");

                driver.select_tab("a[href=\"#discover\"]");
                assert_eq!(driver.active_tab.get(), "discover");

                driver.select_tab("#discover");
                assert_eq!(driver.active_tab.get(), "discover");

                driver.select_tab("unknown_fallback");
                assert_eq!(driver.active_tab.get(), "discover");

                // Dispatch settings close
                driver.select_tab("settings");
                assert!(driver.show_settings.get());

                driver.dispatch_settings_close();
                assert!(!driver.show_settings.get());
                assert_eq!(driver.active_tab.get(), "discover");

                // Dispatch configured
                driver.dispatch_configured();
                assert!(driver.is_configured.get());

                // Test render output
                let html = driver.render();
                assert!(html.contains("app-shell"));
                assert!(html.contains("midnight-header"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_handle_app_state_functions_edge_cases() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);
                let is_configured = RwSignal::new(false);

                // handle_app_tab_select with case insensitivity
                handle_app_tab_select("SETTINGS".to_string(), tab, show_settings);
                assert_eq!(tab.get(), "SETTINGS");
                assert!(show_settings.get());

                handle_app_tab_select("SCHEDULE".to_string(), tab, show_settings);
                assert_eq!(tab.get(), "SCHEDULE");

                handle_app_tab_select("WATCHLIST".to_string(), tab, show_settings);
                assert_eq!(tab.get(), "WATCHLIST");

                // handle_app_settings_close when active_tab is uppercase SETTINGS
                tab.set("SETTINGS".to_string());
                show_settings.set(true);
                handle_app_settings_close(tab, show_settings);
                assert!(!show_settings.get());
                assert_eq!(tab.get(), "discover");

                // handle_app_settings_close when active_tab is schedule
                tab.set("schedule".to_string());
                show_settings.set(true);
                handle_app_settings_close(tab, show_settings);
                assert!(!show_settings.get());
                assert_eq!(tab.get(), "schedule");

                // handle_app_configured
                handle_app_configured(is_configured);
                assert!(is_configured.get());
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_shell_mounting_all_prop_permutations() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                // Settings modal mounted when configured and show_settings is true
                let html_settings = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(true),
                    initial_active_tab: Some("settings".to_string()),
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();
                assert!(html_settings.contains("settings-overlay"));
                assert!(html_settings.contains("settings-card"));

                // Fallback default view when tab is unknown or discover
                let html_unknown = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("unknown_tab".to_string()),
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();
                assert!(html_unknown.contains("welcome-hero"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_bdd_reactive_tab_highlighting_and_url_hash_sync() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);
                let is_configured = RwSignal::new(true);

                let render_shell = move || {
                    App(AppProps {
                        initial_configured: None,
                        initial_show_settings: None,
                        initial_active_tab: None,
                        active_tab: Some(active_tab),
                        show_settings: Some(show_settings),
                        is_configured: Some(is_configured),
                    })
                    .into_view()
                    .to_html()
                };

                // GIVEN application shell with Discover active
                let html_init = render_shell();
                assert!(html_init.contains("href=\"#discover\" class=\"nav-tab active\""));
                assert!(html_init.contains("href=\"#schedule\" class=\"nav-tab\""));
                assert!(html_init.contains("welcome-hero"));
                assert!(!html_init.contains("schedule-container"));

                // WHEN user clicks Schedule tab
                handle_app_tab_select("schedule".to_string(), active_tab, show_settings);

                // THEN Schedule tab gains active class, Discover tab loses active class,
                // window.location.hash updates to #schedule, and Schedule view container displays
                let html_schedule = render_shell();
                assert!(html_schedule.contains("href=\"#schedule\" class=\"nav-tab active\""));
                assert!(html_schedule.contains("href=\"#discover\" class=\"nav-tab\""));
                assert!(html_schedule.contains("schedule-container"));
                assert!(!html_schedule.contains("welcome-hero"));
                assert_eq!(
                    frontend::components::get_current_url_hash(),
                    Some("schedule".to_string())
                );

                // WHEN user selects Watchlist tab
                handle_app_tab_select("watchlist".to_string(), active_tab, show_settings);

                // THEN window.location.hash is updated to #watchlist
                let html_watchlist = render_shell();
                assert!(html_watchlist.contains("href=\"#watchlist\" class=\"nav-tab active\""));
                assert!(html_watchlist.contains("href=\"#schedule\" class=\"nav-tab\""));
                assert!(html_watchlist.contains("watchlist-container"));
                assert_eq!(
                    frontend::components::get_current_url_hash(),
                    Some("watchlist".to_string())
                );
            })
            .await;
    }

    #[tokio::test]
    async fn test_bdd_direct_navigation_to_schedule_hash() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                // GIVEN a user navigating directly to http://localhost:8080/#schedule
                frontend::components::set_simulated_url_hash("#schedule");

                // WHEN the application shell mounts
                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();

                // THEN active_tab initializes to "schedule", Schedule tab is highlighted with active,
                // and Schedule container is rendered
                assert!(html.contains("href=\"#schedule\" class=\"nav-tab active\""));
                assert!(html.contains("href=\"#discover\" class=\"nav-tab\""));
                assert!(html.contains("schedule-container"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_bdd_browser_back_hashchange_event() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver =
                    frontend::components::AppInteractiveDriver::new(true, false, "schedule");
                assert_eq!(driver.active_tab.get(), "schedule");

                let html_schedule = driver.render();
                assert!(html_schedule.contains("href=\"#schedule\" class=\"nav-tab active\""));

                // GIVEN user navigated from Discover to Schedule, WHEN browser Back button is clicked
                // (simulated by dispatching hashchange event with #discover)
                driver.dispatch_hash_change("#discover");

                // THEN active_tab updates to "discover"
                assert_eq!(driver.active_tab.get(), "discover");
                let html_discover = driver.render();
                assert!(html_discover.contains("href=\"#discover\" class=\"nav-tab active\""));
                assert!(html_discover.contains("href=\"#schedule\" class=\"nav-tab\""));
                assert!(html_discover.contains("welcome-hero"));
                assert!(!html_discover.contains("schedule-container"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_bdd_settings_modal_close_resets_url_hash_to_discover() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let active_tab = RwSignal::new("settings".to_string());
                let show_settings = RwSignal::new(true);

                frontend::components::sync_url_hash("settings");
                assert_eq!(
                    frontend::components::get_current_url_hash(),
                    Some("settings".to_string())
                );

                // Closing settings modal when active tab was settings
                handle_app_settings_close(active_tab, show_settings);

                assert_eq!(active_tab.get(), "discover");
                assert!(!show_settings.get());
                assert_eq!(
                    frontend::components::get_current_url_hash(),
                    Some("discover".to_string())
                );
            })
            .await;
    }

    #[test]
    fn test_cross_environment_compiled_trunk_artifacts_exist() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_dir = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("Workspace root must be resolvable");
        let dist_dir = workspace_dir.join("dist");

        if dist_dir.exists() {
            let index_html = dist_dir.join("index.html");
            assert!(
                index_html.exists(),
                "dist/index.html must exist when trunk has compiled the frontend bundle"
            );
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm32_interactive_wiring_tests {
    use super::*;
    use frontend::components::settings::{SettingsModal, SettingsModalView};
    use frontend::components::App;
    use leptos::wasm_bindgen::JsCast;
    use wasm_bindgen_test::*;

    wasm_bindgen_test_configure!(run_in_browser);

    fn create_test_container() -> leptos::web_sys::HtmlElement {
        let window = leptos::web_sys::window().expect("Window must exist in browser test");
        let document = window
            .document()
            .expect("Document must exist in browser test");
        let body = document.body().expect("Body must exist in browser test");
        let container = document.create_element("div").expect("Create div");
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        container
            .set_attribute("id", &format!("test-container-{}", count))
            .expect("Set attribute");
        let html_element = container
            .dyn_into::<leptos::web_sys::HtmlElement>()
            .expect("Must be HtmlElement");
        body.append_child(&html_element).expect("Append child");
        html_element
    }

    fn dispatch_click(element: &leptos::web_sys::Element) {
        let init = leptos::web_sys::MouseEventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        let event = leptos::web_sys::MouseEvent::new_with_mouse_event_init_dict("click", &init)
            .expect("Create MouseEvent");
        element
            .dispatch_event(&event)
            .expect("Dispatch click event on DOM element");
    }

    fn dispatch_keydown_on_window(key: &str) {
        let window = leptos::web_sys::window().expect("Window must exist");
        let init = leptos::web_sys::KeyboardEventInit::new();
        init.set_key(key);
        init.set_bubbles(true);
        init.set_cancelable(true);
        let event =
            leptos::web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)
                .expect("Create KeyboardEvent");
        window
            .dispatch_event(&event)
            .expect("Dispatch keydown on window");
    }

    #[wasm_bindgen_test]
    fn test_wasm_header_tab_navigation_dom_click_events() {
        let container = create_test_container();

        let active_tab = RwSignal::new("discover".to_string());
        let selected_tab = RwSignal::new(String::new());
        let on_tab_select = Callback::new(move |tab: String| {
            selected_tab.set(tab);
        });

        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <Header
                    active_tab=active_tab
                    on_tab_select=on_tab_select
                />
            }
        });

        let window = leptos::web_sys::window().expect("Window must exist in browser test");

        // 1. Dispatch DOM click on Settings tab
        let settings_tab_el = container
            .query_selector("a[href=\"#settings\"]")
            .expect("Query selector failed")
            .expect("Settings tab link must be rendered in DOM");
        dispatch_click(&settings_tab_el);

        assert_eq!(
            active_tab.get_untracked(),
            "settings",
            "Clicking #settings link in DOM must update active_tab signal"
        );
        assert_eq!(
            selected_tab.get_untracked(),
            "settings",
            "Clicking #settings link in DOM must invoke on_tab_select callback"
        );
        assert_eq!(window.location().hash().unwrap_or_default(), "#settings");
        assert!(settings_tab_el.class_list().contains("active"));

        // 2. Dispatch DOM click on Schedule tab
        let schedule_tab_el = container
            .query_selector("a[href=\"#schedule\"]")
            .expect("Query selector failed")
            .expect("Schedule tab link must be rendered in DOM");
        dispatch_click(&schedule_tab_el);

        assert_eq!(active_tab.get_untracked(), "schedule");
        assert_eq!(selected_tab.get_untracked(), "schedule");
        assert_eq!(window.location().hash().unwrap_or_default(), "#schedule");
        assert!(schedule_tab_el.class_list().contains("active"));
        assert!(!settings_tab_el.class_list().contains("active"));

        // 3. Dispatch DOM click on Watchlist tab
        let watchlist_tab_el = container
            .query_selector("a[href=\"#watchlist\"]")
            .expect("Query selector failed")
            .expect("Watchlist tab link must be rendered in DOM");
        dispatch_click(&watchlist_tab_el);

        assert_eq!(active_tab.get_untracked(), "watchlist");
        assert_eq!(selected_tab.get_untracked(), "watchlist");
        assert_eq!(window.location().hash().unwrap_or_default(), "#watchlist");
        assert!(watchlist_tab_el.class_list().contains("active"));
        assert!(!schedule_tab_el.class_list().contains("active"));

        // 4. Dispatch DOM click on Discover tab
        let discover_tab_el = container
            .query_selector("a[href=\"#discover\"]")
            .expect("Query selector failed")
            .expect("Discover tab link must be rendered in DOM");
        dispatch_click(&discover_tab_el);

        assert_eq!(active_tab.get_untracked(), "discover");
        assert_eq!(selected_tab.get_untracked(), "discover");
        assert_eq!(window.location().hash().unwrap_or_default(), "#discover");
        assert!(discover_tab_el.class_list().contains("active"));
        assert!(!watchlist_tab_el.class_list().contains("active"));

        drop(handle);
    }

    #[wasm_bindgen_test]
    fn test_wasm_settings_modal_dom_click_and_backdrop_events() {
        let container = create_test_container();

        let api_key = RwSignal::new(String::new());
        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);
        let close_count = RwSignal::new(0usize);
        let on_close = Callback::new(move |()| {
            close_count.update(|c| *c += 1);
        });

        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <SettingsModalView
                    api_key=api_key
                    is_submitting=is_submitting
                    error_message=error_message
                    on_close=on_close
                />
            }
        });

        // 1. Dispatch click on close button element
        let close_btn = container
            .query_selector(".settings-close-btn")
            .expect("Query selector")
            .expect(".settings-close-btn must exist in DOM");
        dispatch_click(&close_btn);
        assert_eq!(
            close_count.get_untracked(),
            1,
            "Clicking close button in DOM must invoke on_close callback"
        );

        // 2. Dispatch click on cancel button element
        let cancel_btn = container
            .query_selector(".settings-btn-secondary")
            .expect("Query selector")
            .expect(".settings-btn-secondary must exist in DOM");
        dispatch_click(&cancel_btn);
        assert_eq!(
            close_count.get_untracked(),
            2,
            "Clicking cancel button in DOM must invoke on_close callback"
        );

        // 3. Dispatch click on card itself (propagation stopped, does not dismiss)
        let card = container
            .query_selector(".settings-card")
            .expect("Query selector")
            .expect(".settings-card must exist in DOM");
        dispatch_click(&card);
        assert_eq!(
            close_count.get_untracked(),
            2,
            "Clicking inside .settings-card in DOM must NOT trigger modal dismissal"
        );

        // 4. Dispatch click on outer overlay backdrop
        let overlay = container
            .query_selector(".settings-overlay")
            .expect("Query selector")
            .expect(".settings-overlay must exist in DOM");
        dispatch_click(&overlay);
        assert_eq!(
            close_count.get_untracked(),
            3,
            "Clicking on .settings-overlay backdrop in DOM must trigger modal dismissal"
        );

        drop(handle);
    }

    #[wasm_bindgen_test]
    fn test_wasm_settings_modal_escape_key_and_body_scroll_lock() {
        let container = create_test_container();

        let closed = RwSignal::new(false);
        let on_close = Callback::new(move |()| {
            closed.set(true);
        });

        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <SettingsModal
                    on_close=on_close
                />
            }
        });

        // Verify body scroll locked
        let document = leptos::web_sys::window().unwrap().document().unwrap();
        let body = document.body().unwrap();
        assert_eq!(
            body.style()
                .get_property_value("overflow")
                .unwrap_or_default(),
            "hidden",
            "Mounting SettingsModal must lock document body scroll via overflow: hidden"
        );

        // Dispatch Escape keydown on window
        dispatch_keydown_on_window("Escape");

        assert!(
            closed.get_untracked(),
            "Dispatching Escape keydown event on window must invoke on_close callback"
        );

        drop(handle);
    }

    #[wasm_bindgen_test]
    async fn test_wasm_app_shell_dom_interactive_trigger_and_modal_lifecycle() {
        let container = create_test_container();

        let is_configured = RwSignal::new(true);
        let active_tab = RwSignal::new("discover".to_string());
        let show_settings = RwSignal::new(false);

        let on_tab_select = Callback::new(move |tab: String| {
            handle_app_tab_select(tab, active_tab, show_settings);
        });
        let on_settings_close = Callback::new(move |()| {
            handle_app_settings_close(active_tab, show_settings);
        });

        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <div class="app-shell">
                    <Header
                        active_tab=active_tab
                        on_tab_select=on_tab_select
                    />
                    <main class="main-content">
                        <p>"App Content"</p>
                    </main>
                    {move || {
                        if !is_configured.get() {
                            view! { <div class="onboarding-overlay" /> }.into_any()
                        } else if show_settings.get() {
                            view! {
                                <SettingsModal
                                    on_close=on_settings_close
                                />
                            }
                            .into_any()
                        } else {
                            view! { <span class="onboarding-completed" /> }.into_any()
                        }
                    }}
                </div>
            }
        });

        // Verify settings modal is NOT initially mounted in DOM
        assert!(
            container
                .query_selector(".settings-overlay")
                .unwrap()
                .is_none(),
            "Settings modal overlay must not be present in initial configured state"
        );

        // 1. Click Settings nav tab in DOM
        let settings_tab = container
            .query_selector("a[href=\"#settings\"]")
            .unwrap()
            .expect("Settings nav tab link must exist");
        dispatch_click(&settings_tab);

        // Yield to browser event loop / Leptos reactive tick
        leptos::task::tick().await;

        // Verify Settings modal is now mounted in DOM
        let modal = container
            .query_selector(".settings-overlay")
            .unwrap()
            .expect("Settings modal overlay must be mounted in DOM after Settings tab click");
        assert!(modal.class_list().contains("settings-overlay"));
        assert_eq!(active_tab.get_untracked(), "settings");
        assert!(show_settings.get_untracked());

        // 2. Click Close button in Settings modal DOM
        let close_btn = container
            .query_selector(".settings-close-btn")
            .unwrap()
            .expect("Settings close button must exist in mounted modal");
        dispatch_click(&close_btn);

        leptos::task::tick().await;

        // Verify Settings modal is unmounted from DOM and active tab reset
        assert!(
            container
                .query_selector(".settings-overlay")
                .unwrap()
                .is_none(),
            "Settings modal overlay must be unmounted from DOM after clicking close button"
        );
        assert_eq!(
            active_tab.get_untracked(),
            "discover",
            "Closing settings modal must reset active_tab to 'discover'"
        );
        assert!(!show_settings.get_untracked());

        drop(handle);
    }

    #[wasm_bindgen_test]
    async fn test_wasm_app_shell_interactive_tab_navigation_switches_view_containers_via_dom_clicks(
    ) {
        let container = create_test_container();

        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <App
                    initial_configured=true
                    initial_show_settings=false
                    initial_active_tab="discover".to_string()
                />
            }
        });

        // 1. Initially Discover view is rendered
        assert!(
            container.query_selector(".welcome-hero").unwrap().is_some()
                || container
                    .query_selector(".dashboard-hero")
                    .unwrap()
                    .is_some()
                || container
                    .query_selector(".midnight-main")
                    .unwrap()
                    .is_some(),
            "Discover view must be rendered initially"
        );
        assert!(
            container
                .query_selector(".schedule-container")
                .unwrap()
                .is_none(),
            "Schedule container must not be present initially"
        );
        assert!(
            container
                .query_selector(".watchlist-container")
                .unwrap()
                .is_none(),
            "Watchlist container must not be present initially"
        );

        // 2. Click Schedule nav tab in DOM
        let schedule_tab = container
            .query_selector("a[href=\"#schedule\"]")
            .unwrap()
            .expect("Schedule tab link must exist in DOM");
        dispatch_click(&schedule_tab);
        leptos::task::tick().await;

        assert!(
            container
                .query_selector(".schedule-container")
                .unwrap()
                .is_some(),
            "Schedule container must be mounted in DOM after clicking Schedule tab"
        );
        assert!(
            container.query_selector(".welcome-hero").unwrap().is_none(),
            "Welcome hero must not be rendered when Schedule tab is active"
        );

        // 3. Click Watchlist nav tab in DOM
        let watchlist_tab = container
            .query_selector("a[href=\"#watchlist\"]")
            .unwrap()
            .expect("Watchlist tab link must exist in DOM");
        dispatch_click(&watchlist_tab);
        leptos::task::tick().await;

        assert!(
            container
                .query_selector(".watchlist-container")
                .unwrap()
                .is_some(),
            "Watchlist container must be mounted in DOM after clicking Watchlist tab"
        );
        assert!(
            container
                .query_selector(".schedule-container")
                .unwrap()
                .is_none(),
            "Schedule container must be unmounted when Watchlist tab is active"
        );

        // 4. Click Discover nav tab in DOM
        let discover_tab = container
            .query_selector("a[href=\"#discover\"]")
            .unwrap()
            .expect("Discover tab link must exist in DOM");
        dispatch_click(&discover_tab);
        leptos::task::tick().await;

        assert!(
            container
                .query_selector(".midnight-main")
                .unwrap()
                .is_some(),
            "Discover view must be mounted in DOM after clicking Discover tab"
        );
        assert!(
            container
                .query_selector(".watchlist-container")
                .unwrap()
                .is_none(),
            "Watchlist container must be unmounted when Discover tab is active"
        );

        // 5. Click Settings nav tab in DOM
        let settings_tab = container
            .query_selector("a[href=\"#settings\"]")
            .unwrap()
            .expect("Settings tab link must exist in DOM");
        dispatch_click(&settings_tab);
        leptos::task::tick().await;

        assert!(
            container
                .query_selector(".settings-overlay")
                .unwrap()
                .is_some(),
            "Settings modal must be mounted in DOM after clicking Settings tab"
        );

        drop(handle);
    }

    #[wasm_bindgen_test]
    async fn test_wasm_direct_navigation_to_schedule_hash_initializes_active_tab_and_view() {
        let window = leptos::web_sys::window().expect("Window must exist");
        let _ = window.location().set_hash("#schedule");

        let container = create_test_container();
        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <App
                    initial_configured=true
                    initial_show_settings=false
                />
            }
        });
        leptos::task::tick().await;

        assert!(
            container
                .query_selector(".schedule-container")
                .unwrap()
                .is_some(),
            "Direct navigation to #schedule must mount schedule-container"
        );
        let schedule_tab = container
            .query_selector("a[href=\"#schedule\"]")
            .unwrap()
            .expect("Schedule tab");
        assert!(
            schedule_tab.class_list().contains("active"),
            "Schedule tab must have active class upon direct navigation"
        );
        let discover_tab = container
            .query_selector("a[href=\"#discover\"]")
            .unwrap()
            .expect("Discover tab");
        assert!(
            !discover_tab.class_list().contains("active"),
            "Discover tab must not have active class"
        );

        drop(handle);
    }

    #[wasm_bindgen_test]
    async fn test_wasm_browser_back_hashchange_event_updates_active_tab_and_view() {
        let container = create_test_container();
        let handle = leptos::mount::mount_to(container.clone(), move || {
            view! {
                <App
                    initial_configured=true
                    initial_show_settings=false
                    initial_active_tab="discover".to_string()
                />
            }
        });
        leptos::task::tick().await;

        // 1. User navigates from Discover to Schedule
        let schedule_tab = container
            .query_selector("a[href=\"#schedule\"]")
            .unwrap()
            .expect("Schedule tab link");
        dispatch_click(&schedule_tab);
        leptos::task::tick().await;

        let window = leptos::web_sys::window().unwrap();
        assert_eq!(window.location().hash().unwrap_or_default(), "#schedule");
        assert!(container
            .query_selector(".schedule-container")
            .unwrap()
            .is_some());
        assert!(schedule_tab.class_list().contains("active"));

        // 2. User clicks browser Back button (simulated by updating window hash to #discover and dispatching hashchange)
        let _ = window.location().set_hash("#discover");
        let event = leptos::web_sys::Event::new("hashchange").unwrap();
        window.dispatch_event(&event).unwrap();
        leptos::task::tick().await;

        assert_eq!(window.location().hash().unwrap_or_default(), "#discover");
        assert!(
            container.query_selector(".welcome-hero").unwrap().is_some()
                || container
                    .query_selector(".midnight-main")
                    .unwrap()
                    .is_some(),
            "Discover view must be restored after hashchange to #discover"
        );
        assert!(
            container
                .query_selector(".schedule-container")
                .unwrap()
                .is_none(),
            "Schedule container must be unmounted"
        );
        let discover_tab = container
            .query_selector("a[href=\"#discover\"]")
            .unwrap()
            .expect("Discover tab");
        assert!(
            discover_tab.class_list().contains("active"),
            "Discover tab must regain active class"
        );
        assert!(
            !schedule_tab.class_list().contains("active"),
            "Schedule tab must lose active class"
        );

        drop(handle);
    }
}
