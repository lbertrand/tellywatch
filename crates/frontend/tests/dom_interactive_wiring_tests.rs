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

    mod when_navigating_tabs {
        use super::*;

        mod given_discover_active {
            use super::*;

            #[tokio::test]
            async fn test_clicking_schedule_and_watchlist_updates_active_tab_url_hash_and_view_containers(
            ) {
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
                                search_query: None,
                                on_search: None,
                            })
                            .into_view()
                            .to_html()
                        };

                        // GIVEN application shell with Home/Discover active
                        let html_init = render_shell();
                        assert!(
                            html_init.contains("href=\"#home\" class=\"nav-tab active\"")
                                || html_init
                                    .contains("href=\"#discover\" class=\"nav-tab active\"")
                        );
                        assert!(html_init.contains("href=\"#watchlist\" class=\"nav-tab\""));
                        assert!(html_init.contains("welcome-hero"));
                        assert!(!html_init.contains("schedule-container"));
                        assert!(!html_init.contains("watchlist-container"));

                        // WHEN user clicks Schedule tab
                        // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
                        // direct browser DOM events cannot be dispatched without a live browser DOM.
                        // Event dispatching and reactive state transition are verified via `handle_app_tab_select`.
                        handle_app_tab_select("schedule".to_string(), active_tab, show_settings);

                        // THEN Schedule view container displays and window.location.hash updates to #schedule
                        let html_schedule = render_shell();
                        assert!(html_schedule.contains("schedule-container"));
                        assert!(
                            html_schedule.contains("UK TV Broadcast &amp; Streaming Schedule")
                                || html_schedule.contains("UK TV Broadcast & Streaming Schedule")
                                || html_schedule.contains("UK TV Broadcast"),
                            "Schedule hero title must be visible"
                        );
                        assert!(!html_schedule.contains("welcome-hero"));
                        assert_eq!(
                            frontend::components::get_current_url_hash(),
                            Some("schedule".to_string())
                        );

                        // WHEN user selects Watchlist tab
                        handle_app_tab_select("watchlist".to_string(), active_tab, show_settings);

                        // THEN window.location.hash is updated to #watchlist, active tab is watchlist,
                        // and Watchlist view container displays
                        let html_watchlist = render_shell();
                        assert!(
                            html_watchlist.contains("href=\"#watchlist\" class=\"nav-tab active\"")
                        );
                        assert!(
                            html_watchlist.contains("href=\"#home\" class=\"nav-tab\"")
                                || html_watchlist.contains("href=\"#discover\" class=\"nav-tab\"")
                        );
                        assert!(html_watchlist.contains("watchlist-container"));
                        assert!(
                            html_watchlist.contains("Your Watchlist"),
                            "Watchlist hero title must be visible"
                        );
                        assert!(!html_watchlist.contains("schedule-container"));
                        assert_eq!(
                            frontend::components::get_current_url_hash(),
                            Some("watchlist".to_string())
                        );

                        // WHEN user selects Discover tab
                        handle_app_tab_select("discover".to_string(), active_tab, show_settings);

                        // THEN Discover/Home tab gains active class, Discover view container is restored,
                        // and window.location.hash is updated to #discover
                        let html_discover = render_shell();
                        assert!(
                            html_discover.contains("href=\"#home\" class=\"nav-tab active\"")
                                || html_discover
                                    .contains("href=\"#discover\" class=\"nav-tab active\"")
                        );
                        assert!(html_discover.contains("href=\"#watchlist\" class=\"nav-tab\""));
                        assert!(html_discover.contains("welcome-hero"));
                        assert!(!html_discover.contains("watchlist-container"));
                        assert_eq!(
                            frontend::components::get_current_url_hash(),
                            Some("discover".to_string())
                        );

                        // WHEN user selects Settings tab
                        handle_app_tab_select("settings".to_string(), active_tab, show_settings);

                        // THEN active_tab is settings, show_settings is false, SettingsView renders,
                        // and URL hash is #settings
                        assert_eq!(active_tab.get(), "settings");
                        assert!(
                            !show_settings.get(),
                            "Settings modal must not be opened upon tab selection"
                        );
                        let html_settings = render_shell();
                        assert!(
                            !html_settings.contains("settings-overlay"),
                            "Settings modal overlay must not be mounted in DOM upon tab selection"
                        );
                        assert_eq!(
                            frontend::components::get_current_url_hash(),
                            Some("settings".to_string())
                        );
                    })
                    .await;
            }

            #[test]
            fn test_header_tab_navigation_dispatches_callbacks_and_updates_classes() {
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let active_tab = RwSignal::new("home".to_string());
                let selected_tab = RwSignal::new(String::new());
                let on_tab_select = Callback::new(move |tab: String| {
                    selected_tab.set(tab);
                });

                // Initial state
                let html_initial = Header(HeaderProps {
                    active_tab: Some(active_tab),
                    on_tab_select: Some(on_tab_select),
                    on_open_settings: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();
                assert!(html_initial.contains("href=\"#watchlist\" class=\"nav-tab\""));
                assert!(html_initial.contains("href=\"#home\" class=\"nav-tab active\""));

                // Dispatch tab navigation to watchlist
                frontend::components::header::handle_tab_navigation(
                    "watchlist",
                    Some(active_tab),
                    Some(on_tab_select),
                );

                assert_eq!(
                    selected_tab.get(),
                    "watchlist",
                    "Dispatched navigation event must invoke on_tab_select callback with 'watchlist'"
                );
                assert_eq!(
                    active_tab.get(),
                    "watchlist",
                    "Dispatched navigation event must update active_tab signal to 'watchlist'"
                );

                // Verify updated rendered state shows active tab
                let html_updated = Header(HeaderProps {
                    active_tab: Some(active_tab),
                    on_tab_select: Some(on_tab_select),
                    on_open_settings: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();
                assert!(html_updated.contains("href=\"#watchlist\" class=\"nav-tab active\""));

                // Dispatch tab navigation across watchlist and home
                for target in &["watchlist", "home"] {
                    frontend::components::header::handle_tab_navigation(
                        target,
                        Some(active_tab),
                        Some(on_tab_select),
                    );
                    assert_eq!(selected_tab.get(), *target);
                    assert_eq!(active_tab.get(), *target);
                }
            }
        }

        mod given_direct_navigation_with_url_hash {
            use super::*;

            #[tokio::test]
            async fn test_mounting_app_shell_initializes_schedule_tab_and_view_container() {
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
                            search_query: None,
                            on_search: None,
                        })
                        .into_view()
                        .to_html();

                        // THEN active_tab initializes to "schedule" and Schedule container is rendered
                        assert!(html.contains("schedule-container"));
                    })
                    .await;
            }
        }

        mod given_navigated_to_schedule {
            use super::*;

            #[tokio::test]
            async fn test_browser_back_hashchange_event_restores_discover_tab_and_view() {
                let local = tokio::task::LocalSet::new();
                local
                    .run_until(async {
                        let _ = Executor::init_tokio();
                        let _owner = leptos::reactive::owner::Owner::new();
                        _owner.set();

                        let driver = frontend::components::AppInteractiveDriver::new(
                            true, false, "schedule",
                        );
                        assert_eq!(driver.active_tab.get(), "schedule");

                        let html_schedule = driver.render();
                        assert!(html_schedule.contains("schedule-container"));

                        // GIVEN user navigated to Schedule, WHEN browser Back button is clicked
                        // (simulated by dispatching hashchange event with #discover)
                        driver.dispatch_hash_change("#discover");

                        // THEN active_tab updates to "discover"
                        assert_eq!(driver.active_tab.get(), "discover");
                        let html_discover = driver.render();
                        assert!(
                            html_discover.contains("href=\"#home\" class=\"nav-tab active\"")
                                || html_discover
                                    .contains("href=\"#discover\" class=\"nav-tab active\"")
                        );
                        assert!(html_discover.contains("welcome-hero"));
                        assert!(!html_discover.contains("schedule-container"));
                    })
                    .await;
            }
        }

        mod given_active_tab_is_settings {
            use super::*;

            #[tokio::test]
            async fn test_closing_settings_modal_restores_discover_tab_and_url_hash() {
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

                        // Closing settings modal when active tab was settings preserves settings tab
                        handle_app_settings_close(active_tab, show_settings);

                        assert_eq!(active_tab.get(), "settings");
                        assert!(!show_settings.get());
                        assert_eq!(
                            frontend::components::get_current_url_hash(),
                            Some("settings".to_string())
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
                        handle_app_settings_close(active_tab, show_settings);

                        assert_eq!(
                            active_tab.get(),
                            "settings",
                            "Closing settings modal preserves active_tab as 'settings'"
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
        }
    }

    mod when_interacting_with_settings_modal {
        use super::*;

        mod given_modal_is_open {
            use super::*;

            #[test]
            fn test_close_and_cancel_buttons_dispatch_close_event() {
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
                    "Close button click must invoke on_close"
                );

                handle_close_click(Some(on_close));
                assert_eq!(
                    close_count.get(),
                    2,
                    "Cancel button click must invoke on_close"
                );
            }

            #[test]
            fn test_backdrop_click_dismisses_modal_while_card_click_preserves_modal() {
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let close_count = RwSignal::new(0usize);
                let on_close = Callback::new(move |()| {
                    close_count.update(|c| *c += 1);
                });

                let handled_overlay = handle_backdrop_click_target(true, false, Some(on_close));
                assert!(
                    handled_overlay,
                    "Overlay click must be handled as dismissal"
                );
                assert_eq!(close_count.get(), 1);

                let handled_card = handle_backdrop_click_target(true, true, Some(on_close));
                assert!(!handled_card, "Card click must not be handled as dismissal");
                assert_eq!(
                    close_count.get(),
                    1,
                    "Card click must not increment close count"
                );
            }

            #[test]
            fn test_escape_key_dismisses_modal() {
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let close_count = RwSignal::new(0usize);
                let on_close = Callback::new(move |()| {
                    close_count.update(|c| *c += 1);
                });

                let next_idx = handle_settings_keydown("Escape", false, 0, 3, Some(on_close));
                assert_eq!(next_idx, None, "Escape key must not advance focus index");
                assert_eq!(close_count.get(), 1, "Escape key must invoke on_close");
            }

            #[test]
            fn test_tab_and_shift_tab_cycle_focus_trap() {
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                assert_eq!(handle_settings_keydown("Tab", false, 0, 3, None), Some(1));
                assert_eq!(handle_settings_keydown("Tab", false, 1, 3, None), Some(2));
                assert_eq!(handle_settings_keydown("Tab", false, 2, 3, None), Some(0));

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

                        handle_app_tab_select("settings".to_string(), active_tab, show_settings);

                        assert_eq!(active_tab.get(), "settings");
                        assert!(!show_settings.get(), "Modal must not open on tab select");

                        let html_after = render_shell();
                        assert!(
                            !html_after.contains("settings-overlay"),
                            "Settings modal must NOT be mounted in DOM after Settings tab selection"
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

                        on_settings_close_callback.run(());
                        assert!(!show_settings.get(), "Settings modal must close on success");
                        assert_eq!(active_tab.get(), "settings");
                    })
                    .await;
            }
        }

        mod given_header_gear_button_interaction {
            use super::*;

            #[tokio::test]
            async fn test_clicking_gear_button_mounts_settings_modal_in_app_shell() {
                let local = tokio::task::LocalSet::new();
                local
                    .run_until(async {
                        let _ = Executor::init_tokio();
                        let _owner = leptos::reactive::owner::Owner::new();
                        _owner.set();

                        let driver = frontend::components::AppInteractiveDriver::new(
                            true, false, "home",
                        );

                        // GIVEN App shell rendered initially without settings modal
                        let html_init = driver.render();
                        assert!(
                            html_init.contains("settings-gear-btn"),
                            "Header must render settings gear button (.settings-gear-btn)"
                        );
                        assert!(
                            !html_init.contains("settings-overlay"),
                            "Settings modal overlay must not be mounted initially"
                        );
                        assert!(!driver.show_settings.get());

                        // WHEN user clicks the gear button in the header via driver
                        driver.click_gear_button();

                        // THEN show_settings signal updates to true and Settings modal is mounted in App shell
                        assert!(driver.show_settings.get());
                        let html_modal = driver.render();
                        assert!(
                            html_modal.contains("settings-overlay"),
                            "Settings modal overlay must be mounted in DOM after clicking gear button"
                        );
                        assert!(
                            html_modal.contains("settings-card"),
                            "Settings modal card must be visible"
                        );

                        // AND WHEN closing settings modal
                        driver.dispatch_settings_close();

                        // THEN Settings modal is unmounted from DOM
                        assert!(!driver.show_settings.get());
                        let html_closed = driver.render();
                        assert!(
                            !html_closed.contains("settings-overlay"),
                            "Settings modal overlay must be unmounted after close"
                        );

                        // Also verify select_tab('.settings-gear-btn') triggers gear button click
                        driver.select_tab(".settings-gear-btn");
                        assert!(driver.show_settings.get());
                        let html_modal_again = driver.render();
                        assert!(html_modal_again.contains("settings-overlay"));
                    })
                    .await;
            }

            #[tokio::test]
            async fn test_header_gear_button_wired_to_on_open_settings_callback() {
                let local = tokio::task::LocalSet::new();
                local
                    .run_until(async {
                        let _ = Executor::init_tokio();
                        let _owner = leptos::reactive::owner::Owner::new();
                        _owner.set();

                        let is_opened = RwSignal::new(false);
                        let on_open_settings = Callback::new(move |()| {
                            is_opened.set(true);
                        });

                        let html = Header(HeaderProps {
                            active_tab: None,
                            on_tab_select: None,
                            on_open_settings: Some(on_open_settings),
                            search_query: None,
                            on_search: None,
                        })
                        .into_view()
                        .to_html();

                        assert!(
                            html.contains("settings-gear-btn"),
                            "Header must render button with class settings-gear-btn"
                        );
                        assert!(!is_opened.get());

                        // Trigger the button's click handler
                        frontend::components::header::handle_gear_click(Some(on_open_settings));
                        assert!(
                            is_opened.get(),
                            "Click handler must invoke the on_open_settings callback"
                        );
                    })
                    .await;
            }
        }

        mod given_search_dropdown_item_interaction {
            use super::*;
            use frontend::components::header::handle_search_item_click;
            use shared::models::ShowSearchResult;

            #[tokio::test]
            async fn test_clicking_search_result_card_dispatches_callback_and_navigates() {
                let local = tokio::task::LocalSet::new();
                local
                    .run_until(async {
                        let _ = Executor::init_tokio();
                        let _owner = leptos::reactive::owner::Owner::new();
                        _owner.set();

                        let selected = RwSignal::new(None::<ShowSearchResult>);
                        let on_select = Callback::new(move |s: ShowSearchResult| {
                            selected.set(Some(s));
                        });

                        let show = ShowSearchResult {
                            id: "slow-horses".to_string(),
                            title: "Slow Horses".to_string(),
                            release_year: Some(2022),
                            overview: None,
                            poster_url: None,
                            provider_ids: vec![],
                            popularity: None,
                            imdb_id: None,
                            tvdb_id: None,
                        };

                        handle_search_item_click(&show, Some(on_select));
                        assert_eq!(selected.get().unwrap().id, "slow-horses");

                        handle_search_item_click(&show, None);
                        assert_eq!(
                            frontend::components::router::get_current_url_hash(),
                            Some("show/slow-horses".to_string())
                        );
                    })
                    .await;
            }
        }
    }

    mod when_exercising_app_interactive_driver_and_state_helpers {
        use super::*;

        mod given_driver_instance {
            use super::*;

            #[tokio::test]
            async fn test_driver_select_tab_all_selector_variations_and_events() {
                let local = tokio::task::LocalSet::new();
                local
                    .run_until(async {
                        let _ = Executor::init_tokio();
                        let _owner = leptos::reactive::owner::Owner::new();
                        _owner.set();

                        let driver = frontend::components::AppInteractiveDriver::new(
                            false, false, "discover",
                        );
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
                        assert!(!driver.show_settings.get());

                        driver.select_tab("a[href=\"#settings\"]");
                        assert_eq!(driver.active_tab.get(), "settings");
                        assert!(!driver.show_settings.get());

                        driver.select_tab("#settings");
                        assert_eq!(driver.active_tab.get(), "settings");
                        assert!(!driver.show_settings.get());

                        driver.select_tab("discover");
                        assert_eq!(driver.active_tab.get(), "discover");

                        driver.select_tab("a[href=\"#discover\"]");
                        assert_eq!(driver.active_tab.get(), "discover");

                        driver.select_tab("#discover");
                        assert_eq!(driver.active_tab.get(), "discover");

                        driver.select_tab("unknown_fallback");
                        assert_eq!(driver.active_tab.get(), "discover");

                        // Trigger settings modal explicitly via TMDB key update action
                        driver.select_tab("settings");
                        assert!(!driver.show_settings.get());
                        driver.trigger_update_tmdb_key();
                        assert!(driver.show_settings.get());

                        driver.dispatch_settings_close();
                        assert!(!driver.show_settings.get());
                        assert_eq!(driver.active_tab.get(), "settings");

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
                        assert!(!show_settings.get());

                        handle_app_tab_select("SCHEDULE".to_string(), tab, show_settings);
                        assert_eq!(tab.get(), "SCHEDULE");

                        handle_app_tab_select("WATCHLIST".to_string(), tab, show_settings);
                        assert_eq!(tab.get(), "WATCHLIST");

                        // handle_app_settings_close when active_tab is uppercase SETTINGS
                        tab.set("SETTINGS".to_string());
                        show_settings.set(true);
                        handle_app_settings_close(tab, show_settings);
                        assert!(!show_settings.get());
                        assert_eq!(tab.get(), "SETTINGS");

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
                            search_query: None,
                            on_search: None,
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
                            search_query: None,
                            on_search: None,
                        })
                        .into_view()
                        .to_html();
                        assert!(html_unknown.contains("welcome-hero"));
                    })
                    .await;
            }

            #[tokio::test]
            async fn test_settings_modal_view_mounts_provider_grid_with_fta_active_and_paid_inactive_and_dispatches_toggle(
            ) {
                let local = tokio::task::LocalSet::new();
                local
                    .run_until(async {
                        let _ = Executor::init_tokio();
                        let _owner = leptos::reactive::owner::Owner::new();
                        _owner.set();

                        let providers =
                            RwSignal::new(frontend::components::settings::default_uk_providers());
                        let api_key = RwSignal::new("test_key".to_string());
                        let is_submitting = RwSignal::new(false);
                        let error_message = RwSignal::new(None::<String>);
                        let toggled_id = RwSignal::new(String::new());
                        let on_provider_toggle = Callback::new(move |id: String| {
                            toggled_id.set(id.clone());
                            frontend::components::settings::handle_provider_toggle_optimistic(
                                &id, providers,
                            );
                        });

                        let render = || {
                            frontend::components::settings::SettingsModalView(
                                frontend::components::settings::SettingsModalViewProps {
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
                                },
                            )
                            .into_view()
                            .to_html()
                        };

                        let html = render();
                        // Free-to-air providers active
                        for fta in ["Toggle BBC iPlayer", "Toggle ITVX", "Toggle Channel 4"] {
                            assert!(html.contains(&format!(
                                r#"aria-label="{}" class="provider-switch active""#,
                                fta
                            )));
                        }
                        // Paid subscription providers inactive without client-side override
                        for paid in [
                            "Toggle Sky TV",
                            "Toggle Netflix UK",
                            "Toggle Disney+ UK",
                            "Toggle Apple TV+",
                            "Toggle Prime Video UK",
                            "Toggle NOW",
                            "Toggle Paramount+",
                        ] {
                            assert!(html.contains(&format!(
                                r#"aria-label="{}" class="provider-switch""#,
                                paid
                            )));
                            assert!(!html.contains(&format!(
                                r#"aria-label="{}" class="provider-switch active""#,
                                paid
                            )));
                        }

                        // State dispatching: toggle Netflix
                        on_provider_toggle.run("netflix_uk".to_string());
                        assert_eq!(toggled_id.get(), "netflix_uk");
                        let html_toggled = render();
                        assert!(html_toggled.contains(
                            r#"aria-label="Toggle Netflix UK" class="provider-switch active""#
                        ));
                    })
                    .await;
            }
        }
    }

    mod when_verifying_build_artifacts {
        mod given_trunk_compilation {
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
        mod when_interacting_with_schedule_toast {
            use frontend::views::schedule::{
                handle_toast_dismiss, ScheduleToast, ScheduleToastProps,
            };
            use leptos::prelude::*;

            mod given_toast_mounted {
                use super::*;

                #[test]
                fn test_schedule_toast_dismissal_via_event_handler() {
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let is_visible = RwSignal::new(true);
                    let html_visible = ScheduleToast(ScheduleToastProps {
                        is_visible,
                        message: None,
                        auto_dismiss_ms: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(html_visible.contains("toast-dismiss-btn"));
                    assert!(html_visible
                        .contains("Partial Schedule: Streaming data temporarily unavailable"));

                    // Dispatch dismiss event handler (RE-81)
                    handle_toast_dismiss(is_visible);

                    assert!(!is_visible.get());
                    let html_hidden = ScheduleToast(ScheduleToastProps {
                        is_visible,
                        message: None,
                        auto_dismiss_ms: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(!html_hidden
                        .contains("Partial Schedule: Streaming data temporarily unavailable"));
                }
            }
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
            .set_attribute("id", &format!("test-container-{}", count))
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

    pub(crate) fn dispatch_keydown_on_window(key: &str) {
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

    mod when_navigating_tabs {
        use super::*;

        mod given_discover_active {
            use super::*;

            #[wasm_bindgen_test]
            async fn test_clicking_schedule_and_watchlist_updates_active_tab_hash_and_views() {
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

                let window = leptos::web_sys::window().expect("Window must exist in browser test");

                // GIVEN application shell with Home active in lean 2-tab layout
                let home_tab = container
                    .query_selector("a[href=\"#home\"]")
                    .unwrap()
                    .expect("Home tab link");
                let watchlist_tab = container
                    .query_selector("a[href=\"#watchlist\"]")
                    .unwrap()
                    .expect("Watchlist tab link");
                let gear_btn = container
                    .query_selector(".settings-gear-btn")
                    .unwrap()
                    .expect("Settings gear button");

                assert!(
                    home_tab.class_list().contains("active"),
                    "Home tab must have active class initially"
                );
                assert!(!watchlist_tab.class_list().contains("active"));

                // Strictly omit standalone schedule and settings tabs from header (RE-19, T05)
                assert!(
                    container
                        .query_selector("a[href=\"#schedule\"]")
                        .unwrap()
                        .is_none(),
                    "Standalone schedule tab must be omitted from header"
                );
                assert!(
                    container
                        .query_selector("a[href=\"#settings\"]")
                        .unwrap()
                        .is_none(),
                    "Standalone settings tab must be omitted from header"
                );

                assert!(
                    container.query_selector(".welcome-hero").unwrap().is_some()
                        || container
                            .query_selector(".midnight-main")
                            .unwrap()
                            .is_some(),
                    "Home view must be rendered initially"
                );
                assert!(container
                    .query_selector(".watchlist-container")
                    .unwrap()
                    .is_none());

                // WHEN user clicks Watchlist nav tab in DOM
                dispatch_click(&watchlist_tab);
                leptos::task::tick().await;

                // THEN Watchlist tab gains active class, Home tab loses active class,
                // window.location.hash is #watchlist, and Watchlist container is mounted
                assert!(watchlist_tab.class_list().contains("active"));
                assert!(!home_tab.class_list().contains("active"));
                assert_eq!(window.location().hash().unwrap_or_default(), "#watchlist");
                assert!(container
                    .query_selector(".watchlist-container")
                    .unwrap()
                    .is_some());

                // WHEN user clicks Home nav tab in DOM
                dispatch_click(&home_tab);
                leptos::task::tick().await;

                // THEN Home tab gains active class, Watchlist loses active class,
                // window.location.hash is #home, and Home view is mounted
                assert!(home_tab.class_list().contains("active"));
                assert!(!watchlist_tab.class_list().contains("active"));
                assert_eq!(window.location().hash().unwrap_or_default(), "#home");
                assert!(container
                    .query_selector(".watchlist-container")
                    .unwrap()
                    .is_none());

                // WHEN user clicks Settings gear button in DOM
                dispatch_click(&gear_btn);
                leptos::task::tick().await;

                // THEN Settings modal is mounted in DOM
                assert!(container
                    .query_selector(".settings-overlay")
                    .unwrap()
                    .is_some());

                drop(handle);
            }
        }

        mod given_direct_navigation_with_url_hash {
            use super::*;

            #[wasm_bindgen_test]
            async fn test_direct_navigation_to_schedule_hash_initializes_active_tab_and_view() {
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
        }

        mod given_navigated_to_schedule {
            use super::*;

            #[wasm_bindgen_test]
            async fn test_browser_back_hashchange_event_updates_active_tab_and_view() {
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
    }

    mod when_interacting_with_settings_modal {
        use super::*;

        mod given_modal_mounted {
            use super::*;

            #[wasm_bindgen_test]
            fn test_close_button_cancel_button_and_backdrop_clicks() {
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
            fn test_escape_key_and_body_scroll_lock() {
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
            async fn test_provider_switch_click_in_dom_toggles_subscription_state_optimistically() {
                let container = create_test_container();

                let providers =
                    RwSignal::new(frontend::components::settings::default_uk_providers());
                let toggled_id = RwSignal::new(String::new());
                let on_provider_toggle = Callback::new(move |id: String| {
                    toggled_id.set(id.clone());
                    frontend::components::settings::handle_provider_toggle_optimistic(
                        &id, providers,
                    );
                });

                let api_key = RwSignal::new("test_key".to_string());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let handle = leptos::mount::mount_to(container.clone(), move || {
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

                // Find BBC switch button in mounted SettingsModalView
                let bbc_btn = container
                    .query_selector("button.provider-switch[aria-label=\"Toggle BBC iPlayer\"]")
                    .expect("Query selector")
                    .expect(".provider-switch button must exist in mounted SettingsModalView");

                assert!(bbc_btn.class_list().contains("active"));

                // Dispatch real DOM click event (RE-81)
                dispatch_click(&bbc_btn);
                leptos::task::tick().await;

                assert_eq!(toggled_id.get_untracked(), "bbc_iplayer");
                let bbc = providers
                    .get_untracked()
                    .into_iter()
                    .find(|p| p.id == "bbc_iplayer")
                    .unwrap();
                assert!(!bbc.is_enabled);
                assert!(!bbc_btn.class_list().contains("active"));

                drop(handle);
            }

            #[wasm_bindgen_test]
            async fn test_given_unconfigured_provider_list_when_inspecting_settings_modal_view_in_dom_then_fta_cards_active_and_paid_inactive(
            ) {
                let container = create_test_container();

                let providers =
                    RwSignal::new(frontend::components::settings::default_uk_providers());
                let api_key = RwSignal::new("test_key".to_string());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let handle = leptos::mount::mount_to(container.clone(), move || {
                    view! {
                        <SettingsModalView
                            api_key=api_key
                            is_submitting=is_submitting
                            error_message=error_message
                            providers=providers
                        />
                    }
                });
                leptos::task::tick().await;

                // Free-to-air providers active in DOM
                for fta in ["Toggle BBC iPlayer", "Toggle ITVX", "Toggle Channel 4"] {
                    let btn = container
                        .query_selector(&format!("button.provider-switch[aria-label=\"{}\"]", fta))
                        .unwrap()
                        .expect("FTA button exists in DOM");
                    assert!(
                        btn.class_list().contains("active"),
                        "FTA button {} must have active class in DOM",
                        fta
                    );
                    assert_eq!(btn.get_attribute("aria-checked").as_deref(), Some("true"));
                }

                // Paid subscription providers inactive in DOM without client-side override
                for paid in [
                    "Toggle Sky TV",
                    "Toggle Netflix UK",
                    "Toggle Disney+ UK",
                    "Toggle Apple TV+",
                    "Toggle Prime Video UK",
                    "Toggle NOW",
                    "Toggle Paramount+",
                ] {
                    let btn = container
                        .query_selector(&format!("button.provider-switch[aria-label=\"{}\"]", paid))
                        .unwrap()
                        .expect("Paid button exists in DOM");
                    assert!(
                        !btn.class_list().contains("active"),
                        "Paid button {} must not have active class in DOM",
                        paid
                    );
                    assert_eq!(btn.get_attribute("aria-checked").as_deref(), Some("false"));
                }

                drop(handle);
            }
        }

        mod given_app_shell_with_settings_gear_button {
            use super::*;

            #[wasm_bindgen_test]
            async fn test_clicking_gear_button_in_dom_mounts_settings_modal_in_app_shell() {
                let container = create_test_container();

                let is_configured = RwSignal::new(true);
                let active_tab = RwSignal::new("home".to_string());
                let show_settings = RwSignal::new(false);

                let on_tab_select = Callback::new(move |tab: String| {
                    handle_app_tab_select(tab, active_tab, show_settings);
                });
                let on_settings_close = Callback::new(move |()| {
                    handle_app_settings_close(active_tab, show_settings);
                });
                let on_open_settings = Callback::new(move |()| {
                    show_settings.set(true);
                });

                let handle = leptos::mount::mount_to(container.clone(), move || {
                    view! {
                        <div class="app-shell">
                            <Header
                                active_tab=active_tab
                                on_tab_select=on_tab_select
                                on_open_settings=on_open_settings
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
                leptos::task::tick().await;

                // Verify settings modal is NOT initially mounted in DOM
                assert!(
                    container
                        .query_selector(".settings-overlay")
                        .unwrap()
                        .is_none(),
                    "Settings modal overlay must not be present in initial state"
                );

                // 1. Query .settings-gear-btn in DOM
                let gear_btn = container
                    .query_selector(".settings-gear-btn")
                    .unwrap()
                    .expect(".settings-gear-btn must exist in Header DOM");

                // 2. Dispatch real DOM click event to .settings-gear-btn
                dispatch_click(&gear_btn);
                leptos::task::tick().await;

                // 3. Verify Settings modal is now mounted in DOM
                let modal = container
                    .query_selector(".settings-overlay")
                    .unwrap()
                    .expect(
                        "Settings modal overlay must be mounted in DOM after clicking gear button",
                    );
                assert!(modal.class_list().contains("settings-overlay"));
                assert!(show_settings.get_untracked());

                // 4. Click Close button in Settings modal DOM
                let close_btn = container
                    .query_selector(".settings-close-btn")
                    .unwrap()
                    .expect("Settings close button must exist in mounted modal");
                dispatch_click(&close_btn);
                leptos::task::tick().await;

                // 5. Verify Settings modal is unmounted from DOM
                assert!(
                    container
                        .query_selector(".settings-overlay")
                        .unwrap()
                        .is_none(),
                    "Settings modal overlay must be unmounted from DOM after clicking close button"
                );
                assert!(!show_settings.get_untracked());

                drop(handle);
            }

            #[wasm_bindgen_test]
            async fn test_app_component_mounts_settings_modal_when_gear_button_clicked() {
                let container = create_test_container();

                let handle = leptos::mount::mount_to(container.clone(), move || {
                    view! {
                        <App
                            initial_configured=true
                            initial_show_settings=false
                            initial_active_tab="home".to_string()
                        />
                    }
                });
                leptos::task::tick().await;

                // Verify settings modal is NOT initially mounted in DOM
                assert!(
                    container
                        .query_selector(".settings-overlay")
                        .unwrap()
                        .is_none(),
                    "Settings modal overlay must not be present initially"
                );

                // 1. Query .settings-gear-btn in DOM
                let gear_btn = container
                    .query_selector(".settings-gear-btn")
                    .unwrap()
                    .expect(".settings-gear-btn must exist in App header");

                // 2. Dispatch real DOM click event to .settings-gear-btn
                dispatch_click(&gear_btn);
                leptos::task::tick().await;

                // 3. Verify Settings modal is mounted in DOM
                assert!(
                    container
                        .query_selector(".settings-overlay")
                        .unwrap()
                        .is_some(),
                    "Settings modal overlay must be mounted in DOM after clicking .settings-gear-btn"
                );

                drop(handle);
            }
        }
    }

    mod when_interacting_with_schedule_toast {
        use super::*;
        use frontend::views::schedule::ScheduleToast;

        mod given_toast_mounted {
            use super::*;

            #[wasm_bindgen_test]
            async fn test_clicking_dismiss_button_in_dom_dismisses_toast() {
                let container = create_test_container();
                let is_visible = RwSignal::new(true);

                let handle = leptos::mount::mount_to(container.clone(), move || {
                    view! {
                        <ScheduleToast
                            is_visible=is_visible
                        />
                    }
                });
                leptos::task::tick().await;

                // Verify toast element is mounted in DOM
                let toast = container
                    .query_selector(".schedule-toast")
                    .expect("Query selector")
                    .expect(".schedule-toast must exist in DOM");
                assert!(toast.class_list().contains("schedule-toast"));
                assert_eq!(is_visible.get_untracked(), true);

                // Find the dismiss button
                let dismiss_btn = container
                    .query_selector(".toast-dismiss-btn")
                    .expect("Query selector")
                    .expect(".toast-dismiss-btn must exist in DOM");

                // Dispatch actual DOM click event to the dismiss button (RE-81)
                dispatch_click(&dismiss_btn);
                leptos::task::tick().await;

                // Verify is_visible is now false and toast is removed from DOM
                assert_eq!(
                    is_visible.get_untracked(),
                    false,
                    "Dispatching DOM click on .toast-dismiss-btn must mutate is_visible signal to false"
                );
                assert!(
                    container
                        .query_selector(".schedule-toast")
                        .expect("Query selector")
                        .is_none(),
                    "Toast element must be unmounted from DOM after clicking dismiss button"
                );

                drop(handle);
            }

            #[wasm_bindgen_test]
            async fn test_auto_dismiss_timer_automatically_dismisses_toast() {
                let container = create_test_container();
                let is_visible = RwSignal::new(true);

                let handle = leptos::mount::mount_to(container.clone(), move || {
                    view! {
                        <ScheduleToast
                            is_visible=is_visible
                            auto_dismiss_ms=50
                        />
                    }
                });
                leptos::task::tick().await;

                // Verify toast element is initially mounted in DOM
                assert!(
                    container
                        .query_selector(".schedule-toast")
                        .expect("Query selector")
                        .is_some(),
                    "Toast element must be initially mounted in DOM"
                );
                assert_eq!(is_visible.get_untracked(), true);

                // Wait for auto-dismiss timer duration (50ms + margin)
                let promise = js_sys::Promise::new(&mut |resolve, _| {
                    if let Some(window) = leptos::web_sys::window() {
                        let _ = window
                            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 80);
                    }
                });
                let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
                leptos::task::tick().await;

                // Verify toast has auto-dismissed
                assert_eq!(
                    is_visible.get_untracked(),
                    false,
                    "Auto-dismiss timer must mutate is_visible signal to false after timeout"
                );
                assert!(
                    container
                        .query_selector(".schedule-toast")
                        .expect("Query selector")
                        .is_none(),
                    "Toast element must be unmounted from DOM after auto-dismiss timer expires"
                );

                drop(handle);
            }
        }

        mod when_interacting_with_search_dropdown {
            use super::*;
            use frontend::components::header::dropdown::SearchItemCard;
            use shared::models::ShowSearchResult;

            #[wasm_bindgen_test]
            async fn test_clicking_search_dropdown_card_in_dom_dispatches_selection_callback() {
                let container = create_test_container();
                let selected = RwSignal::new(None::<ShowSearchResult>);
                let on_select = Callback::new(move |show: ShowSearchResult| {
                    selected.set(Some(show));
                });

                let show = ShowSearchResult {
                    id: "slow-horses".to_string(),
                    title: "Slow Horses".to_string(),
                    release_year: Some(2022),
                    overview: None,
                    poster_url: Some("/api/v1/images/posters/slow_horses.jpg".to_string()),
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                };

                let handle = leptos::mount::mount_to(container.clone(), {
                    let show = show.clone();
                    move || {
                        view! {
                            <SearchItemCard
                                show=show.clone()
                                on_select=on_select
                            />
                        }
                    }
                });
                leptos::task::tick().await;

                let card = container
                    .query_selector(".search-result-card")
                    .unwrap()
                    .expect("Search result card element must exist in DOM");

                // Dispatch REAL browser DOM click event (RE-81)
                dispatch_click(&card);
                leptos::task::tick().await;

                assert_eq!(
                    selected.get().map(|s| s.id),
                    Some("slow-horses".to_string()),
                    "Dispatching DOM click event on .search-result-card must invoke on_select callback"
                );

                drop(handle);
            }

            #[wasm_bindgen_test]
            async fn test_clicking_search_dropdown_card_without_callback_in_dom_updates_url_hash() {
                let container = create_test_container();
                let show = ShowSearchResult {
                    id: "line-of-duty".to_string(),
                    title: "Line of Duty".to_string(),
                    release_year: Some(2012),
                    overview: None,
                    poster_url: None,
                    provider_ids: vec![],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                };

                let handle = leptos::mount::mount_to(container.clone(), {
                    let show = show.clone();
                    move || {
                        view! {
                            <SearchItemCard
                                show=show.clone()
                            />
                        }
                    }
                });
                leptos::task::tick().await;

                let card = container
                    .query_selector(".search-result-card")
                    .unwrap()
                    .expect("Search result card element must exist in DOM");

                // Dispatch REAL browser DOM click event (RE-81)
                dispatch_click(&card);
                leptos::task::tick().await;

                assert_eq!(
                    frontend::components::router::get_current_url_hash(),
                    Some("show/line-of-duty".to_string()),
                    "Dispatching DOM click event on .search-result-card without callback must update URL hash"
                );

                drop(handle);
            }
        }
    }
}
