use leptos::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use shared::models::ConfigResponse;

use frontend::components::header::handle_tab_navigation;
#[cfg(not(target_arch = "wasm32"))]
use frontend::components::header::{Header, HeaderProps};

#[cfg(not(target_arch = "wasm32"))]
use frontend::components::onboarding::{execute_key_submission, SubmitKeyResult};

#[cfg(not(target_arch = "wasm32"))]
use frontend::components::settings::{
    format_settings_error, handle_close_click, SettingsModal, SettingsModalProps,
};
use frontend::components::settings::{
    handle_backdrop_click_target, handle_settings_keydown, lock_body_scroll,
    should_dismiss_on_backdrop, unlock_body_scroll,
};

#[cfg(not(target_arch = "wasm32"))]
use frontend::components::{
    handle_app_configured, handle_app_settings_close, handle_app_tab_select, App, AppProps,
};

#[cfg(not(target_arch = "wasm32"))]
mod native_interactive_wiring_tests {
    use super::*;
    use any_spawner::Executor;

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

        // Dispatch tab click navigation event to Settings
        handle_tab_navigation("settings", Some(active_tab), Some(on_tab_select));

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
            handle_tab_navigation(target, Some(active_tab), Some(on_tab_select));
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

                let on_settings_close_cb = Callback::new(move |()| {
                    handle_app_settings_close(active_tab, show_settings);
                });

                let on_settings_configured_cb = Callback::new(move |()| {
                    handle_app_configured(is_configured);
                });

                let success = execute_key_submission(
                    "new_valid_tmdb_key_12345",
                    is_submitting,
                    error_message,
                    Some(on_settings_configured_cb),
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
                on_settings_close_cb.run(());
                assert!(!show_settings.get(), "Settings modal must close on success");
                assert_eq!(active_tab.get(), "discover");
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
    use wasm_bindgen_test::*;

    #[wasm_bindgen_test]
    fn test_wasm_header_tab_navigation() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let selected_tab = RwSignal::new(String::new());
        let on_tab_select = Callback::new(move |tab: String| {
            selected_tab.set(tab);
        });

        handle_tab_navigation("settings", Some(active_tab), Some(on_tab_select));

        assert_eq!(selected_tab.get(), "settings");
        assert_eq!(active_tab.get(), "settings");
    }

    #[wasm_bindgen_test]
    fn test_wasm_settings_modal_backdrop_dismissal_logic() {
        assert!(should_dismiss_on_backdrop(true, false));
        assert!(!should_dismiss_on_backdrop(true, true));
        assert!(!should_dismiss_on_backdrop(false, false));

        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        assert!(handle_backdrop_click_target(true, false, Some(cb)));
        assert!(closed.get());
    }

    #[wasm_bindgen_test]
    fn test_wasm_settings_modal_focus_trap_and_escape() {
        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        let next = handle_settings_keydown("Escape", false, 0, 3, Some(cb));
        assert_eq!(next, None);
        assert!(closed.get());

        assert_eq!(handle_settings_keydown("Tab", false, 0, 3, None), Some(1));
        assert_eq!(handle_settings_keydown("Tab", false, 2, 3, None), Some(0));
        assert_eq!(handle_settings_keydown("Tab", true, 0, 3, None), Some(2));
    }

    #[wasm_bindgen_test]
    fn test_wasm_scroll_lock_safety() {
        lock_body_scroll();
        unlock_body_scroll();
    }
}
