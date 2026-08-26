use any_spawner::Executor;
use frontend::components::header::{handle_tab_navigation, Header, HeaderProps};
use frontend::components::onboarding::{execute_key_submission, SubmitKeyResult};
use frontend::components::settings::{
    format_settings_error, handle_backdrop_click_target, handle_close_click,
    handle_settings_keydown, handle_settings_submit, lock_body_scroll, should_dismiss_on_backdrop,
    unlock_body_scroll, SettingsModal, SettingsModalProps, SettingsModalView,
    SettingsModalViewProps,
};
use frontend::components::{
    handle_app_configured, handle_app_settings_close, handle_app_tab_select, App, AppProps,
};
use leptos::prelude::*;
use shared::models::ConfigResponse;

mod when_formatting_settings_error {
    use super::*;

    #[test]
    fn handles_400_bad_request_with_mandated_message() {
        assert_eq!(
            format_settings_error(Some(400), None),
            "Invalid TMDB API key, please verify"
        );
    }

    #[test]
    fn handles_504_gateway_timeout() {
        assert_eq!(
            format_settings_error(Some(504), None),
            "TMDB validation timed out, please try again"
        );
    }

    #[test]
    fn handles_502_bad_gateway() {
        assert_eq!(
            format_settings_error(Some(502), None),
            "TMDB validation service error, please try again later"
        );
    }

    #[test]
    fn handles_generic_http_error() {
        assert_eq!(
            format_settings_error(Some(403), None),
            "Failed to validate TMDB API key (HTTP 403)"
        );
        assert_eq!(
            format_settings_error(Some(500), None),
            "Failed to validate TMDB API key (HTTP 500)"
        );
    }

    #[test]
    fn handles_none_as_network_error() {
        assert_eq!(
            format_settings_error(None, None),
            "Network error during validation, please check your connection"
        );
    }

    #[test]
    fn handles_custom_override_message() {
        assert_eq!(
            format_settings_error(Some(400), Some("Custom error")),
            "Custom error"
        );
        assert_eq!(
            format_settings_error(None, Some("Custom network down")),
            "Custom network down"
        );
        assert_eq!(
            format_settings_error(Some(400), Some("   ")),
            "Invalid TMDB API key, please verify"
        );
    }
}

mod when_dispatching_settings_modal_click_events {
    use super::*;

    #[test]
    fn backdrop_click_dismisses_only_when_clicking_overlay_and_not_card() {
        // True when clicked on overlay and not card
        assert!(should_dismiss_on_backdrop(true, false));
        // False when clicked inside card
        assert!(!should_dismiss_on_backdrop(true, true));
        // False when clicked outside overlay
        assert!(!should_dismiss_on_backdrop(false, false));
    }

    #[test]
    fn backdrop_click_on_overlay_dispatches_close_callback() {
        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        let handled = handle_backdrop_click_target(true, false, Some(cb));
        assert!(handled, "Overlay click must be handled as dismissal");
        assert!(closed.get(), "Close callback must be dispatched");
    }

    #[test]
    fn backdrop_click_within_card_does_not_dispatch_close_callback() {
        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        let handled = handle_backdrop_click_target(true, true, Some(cb));
        assert!(
            !handled,
            "Card click must not be handled as backdrop dismissal"
        );
        assert!(!closed.get(), "Close callback must not be dispatched");
    }

    #[test]
    fn close_button_click_dispatches_close_callback() {
        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        handle_close_click(Some(cb));
        assert!(closed.get(), "Close button must dispatch close callback");
    }

    #[test]
    fn cancel_button_click_dispatches_close_callback() {
        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        handle_close_click(Some(cb));
        assert!(closed.get(), "Cancel button must dispatch close callback");
    }

    #[test]
    fn click_handlers_without_callbacks_are_safe_noops() {
        assert!(!handle_backdrop_click_target(false, false, None));
        assert!(handle_backdrop_click_target(true, false, None));
        handle_close_click(None);
    }
}

mod when_dispatching_keyboard_and_focus_events {
    use super::*;

    #[test]
    fn escape_key_triggers_on_close_callback() {
        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        let next_idx = handle_settings_keydown("Escape", false, 0, 4, Some(cb));
        assert_eq!(next_idx, None);
        assert!(closed.get(), "Escape key must trigger on_close");
    }

    #[test]
    fn tab_key_cycles_forward_with_wrapping() {
        let next_0 = handle_settings_keydown("Tab", false, 0, 4, None);
        assert_eq!(next_0, Some(1));

        let next_3 = handle_settings_keydown("Tab", false, 3, 4, None);
        assert_eq!(
            next_3,
            Some(0),
            "Tab on last element must wrap to first element (0)"
        );
    }

    #[test]
    fn shift_tab_cycles_backward_with_wrapping() {
        let next_2 = handle_settings_keydown("Tab", true, 2, 4, None);
        assert_eq!(next_2, Some(1));

        let next_0 = handle_settings_keydown("Tab", true, 0, 4, None);
        assert_eq!(
            next_0,
            Some(3),
            "Shift+Tab on first element must wrap to last element (3)"
        );
    }

    #[test]
    fn escape_without_callback_returns_none() {
        let next = handle_settings_keydown("Escape", false, 0, 4, None);
        assert_eq!(next, None);
    }

    #[test]
    fn tab_with_zero_elements_returns_none() {
        let next = handle_settings_keydown("Tab", false, 0, 0, None);
        assert_eq!(next, None);
    }

    #[test]
    fn other_keys_return_none_without_side_effects() {
        let closed = RwSignal::new(false);
        let cb = Callback::new(move |()| closed.set(true));

        let next_enter = handle_settings_keydown("Enter", false, 1, 4, Some(cb));
        assert_eq!(next_enter, None);
        assert!(!closed.get());
    }
}

mod when_dispatching_header_navigation_events {
    use super::*;

    #[tokio::test]
    async fn highlights_active_tab_based_on_signal() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let active_tab = RwSignal::new("settings".to_string());
                let html = Header(HeaderProps {
                    active_tab: Some(active_tab),
                    on_tab_select: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("href=\"#settings\" class=\"nav-tab active\"")
                        || html.contains("class=\"nav-tab active\" href=\"#settings\"")
                        || (html.contains("href=\"#settings\"") && html.contains("active")),
                    "Settings tab must have active class when active_tab is settings"
                );
            })
            .await;
    }

    #[test]
    fn selecting_settings_tab_updates_signal_and_invokes_callback() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let selected = RwSignal::new(String::new());
        let cb = Callback::new(move |tab: String| {
            selected.set(tab);
        });

        handle_tab_navigation("settings", Some(active_tab), Some(cb));
        assert_eq!(active_tab.get(), "settings");
        assert_eq!(selected.get(), "settings");
    }

    #[test]
    fn selecting_other_tabs_updates_signal_and_invokes_callback() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("settings".to_string());
        let selected = RwSignal::new(String::new());
        let cb = Callback::new(move |tab: String| {
            selected.set(tab);
        });

        handle_tab_navigation("schedule", Some(active_tab), Some(cb));
        assert_eq!(active_tab.get(), "schedule");
        assert_eq!(selected.get(), "schedule");

        handle_tab_navigation("watchlist", Some(active_tab), Some(cb));
        assert_eq!(active_tab.get(), "watchlist");
        assert_eq!(selected.get(), "watchlist");

        handle_tab_navigation("discover", Some(active_tab), Some(cb));
        assert_eq!(active_tab.get(), "discover");
        assert_eq!(selected.get(), "discover");
    }

    #[test]
    fn tab_navigation_without_optional_parameters_is_safe() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        handle_tab_navigation("settings", Some(active_tab), None);
        assert_eq!(active_tab.get(), "settings");

        let selected = RwSignal::new(String::new());
        let cb = Callback::new(move |tab: String| {
            selected.set(tab);
        });
        handle_tab_navigation("schedule", None, Some(cb));
        assert_eq!(selected.get(), "schedule");

        handle_tab_navigation("watchlist", None, None);
    }
}

mod when_rendering_settings_modal {
    use super::*;

    #[tokio::test]
    async fn renders_settings_modal_with_theme_classes_and_dialog_semantics() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = SettingsModal(SettingsModalProps {
                    on_close: None,
                    on_configured: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("settings-overlay"),
                    "SettingsModal must render settings-overlay"
                );
                assert!(
                    html.contains("settings-card"),
                    "SettingsModal must render settings-card"
                );
                assert!(
                    html.contains("SETTINGS"),
                    "SettingsModal must render SETTINGS badge"
                );
                assert!(
                    html.contains("TMDB Configuration") || html.contains("Settings"),
                    "SettingsModal must render title"
                );
                assert!(
                    html.contains("tmdb-settings-key-input") || html.contains("settings-input"),
                    "SettingsModal must render settings key input"
                );
                assert!(
                    html.contains("Save Changes") || html.contains("Save"),
                    "SettingsModal must render save button"
                );
                assert!(
                    html.contains("Cancel") || html.contains("Close"),
                    "SettingsModal must render cancel/close button"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn renders_settings_modal_view_error_state_reactively() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new(String::new());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let render = move || {
                    SettingsModalView(SettingsModalViewProps {
                        api_key,
                        is_submitting,
                        error_message,
                        on_submit: None,
                        on_close: None,
                    })
                    .into_view()
                    .to_html()
                };

                assert!(render().contains("hidden"));
                error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
                let html = render();
                assert!(!html.contains("class=\"settings-error hidden\""));
                assert!(html.contains("Invalid TMDB API key, please verify"));
            })
            .await;
    }

    #[tokio::test]
    async fn renders_settings_modal_loading_state_when_submitting() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new(String::new());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let render = move || {
                    SettingsModalView(SettingsModalViewProps {
                        api_key,
                        is_submitting,
                        error_message,
                        on_submit: None,
                        on_close: None,
                    })
                    .into_view()
                    .to_html()
                };

                let html_idle = render();
                assert!(!html_idle.contains("disabled"));
                assert!(html_idle.contains("Save Changes"));

                is_submitting.set(true);
                let html_submitting = render();
                assert!(html_submitting.contains("disabled"));
                assert!(html_submitting.contains("spinner"));
                assert!(
                    html_submitting.contains("Validating &amp; Saving...")
                        || html_submitting.contains("Validating & Saving...")
                );
            })
            .await;
    }
}

mod when_verifying_settings_app_integration {
    use super::*;

    #[tokio::test]
    async fn app_renders_settings_modal_when_initial_show_settings_is_true() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(true),
                    initial_active_tab: Some("settings".to_string()),
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("settings-overlay"),
                    "Settings modal overlay must be rendered when show_settings is true"
                );
                assert!(
                    html.contains("settings-card"),
                    "Settings modal card must be rendered when show_settings is true"
                );
                assert!(
                    html.contains("midnight-main"),
                    "Dashboard container must still be present in DOM under modal"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_does_not_render_settings_modal_when_show_settings_is_false() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("discover".to_string()),
                })
                .into_view()
                .to_html();

                assert!(
                    !html.contains("settings-overlay"),
                    "Settings modal overlay must not be rendered when show_settings is false"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_reactively_opens_and_closes_settings_modal_via_event_handlers() {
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
                                on_tab_select=Callback::new(move |t| handle_app_tab_select(t, active_tab, show_settings))
                            />
                            <frontend::components::main_container::MainContainer />
                            <frontend::components::sync_footer::SyncFooter />
                            {move || {
                                if !is_configured.get() {
                                    view! {
                                        <frontend::components::onboarding::OnboardingModal />
                                    }.into_any()
                                } else if show_settings.get() {
                                    view! {
                                        <SettingsModal
                                            on_close=Callback::new(move |()| handle_app_settings_close(active_tab, show_settings))
                                        />
                                    }.into_any()
                                } else {
                                    view! { <span class="onboarding-completed" /> }.into_any()
                                }
                            }}
                        </div>
                    }
                    .to_html()
                };

                // 1. Initially closed on discover tab
                let html_init = render_shell();
                assert!(!html_init.contains("settings-overlay"));
                assert_eq!(active_tab.get(), "discover");

                // 2. User selects Settings navigation tab -> triggers handle_app_tab_select
                handle_app_tab_select("settings".to_string(), active_tab, show_settings);
                assert!(show_settings.get(), "show_settings must be true");
                assert_eq!(active_tab.get(), "settings");

                let html_open = render_shell();
                assert!(
                    html_open.contains("settings-overlay"),
                    "Settings modal overlay must open upon selecting Settings tab"
                );
                assert!(html_open.contains("settings-card"));

                // 3. User closes Settings modal (Escape / backdrop / cancel) -> triggers handle_app_settings_close
                handle_app_settings_close(active_tab, show_settings);
                assert!(!show_settings.get(), "show_settings must be false");
                assert_eq!(active_tab.get(), "discover", "active_tab must reset to discover");

                let html_closed = render_shell();
                assert!(
                    !html_closed.contains("settings-overlay"),
                    "Settings modal overlay must close and reset tab to discover"
                );
            })
            .await;
    }

    #[test]
    fn app_configured_event_handler_updates_is_configured_signal() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_configured = RwSignal::new(false);
        handle_app_configured(is_configured);
        assert!(is_configured.get());
    }
}

mod when_executing_settings_key_submission {
    use super::*;

    #[tokio::test]
    async fn rejects_empty_key_and_sets_mandated_error() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);
        let configured = RwSignal::new(false);
        let cb = Callback::new(move |()| configured.set(true));

        let mut api_called = false;
        let success = execute_key_submission("", is_submitting, error_message, Some(cb), |_req| {
            api_called = true;
            async {
                SubmitKeyResult::Success(ConfigResponse {
                    is_configured: true,
                })
            }
        })
        .await;

        assert!(!success);
        assert!(!api_called);
        assert_eq!(
            error_message.get(),
            Some("Invalid TMDB API key, please verify".to_string())
        );
        assert!(!configured.get());
    }

    #[tokio::test]
    async fn rejects_whitespace_only_key_and_sets_mandated_error() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);

        let success = execute_key_submission(
            "   \t  \n  ",
            is_submitting,
            error_message,
            None,
            |_req| async {
                SubmitKeyResult::Success(ConfigResponse {
                    is_configured: true,
                })
            },
        )
        .await;

        assert!(!success);
        assert_eq!(
            error_message.get(),
            Some("Invalid TMDB API key, please verify".to_string())
        );
    }

    #[tokio::test]
    async fn handles_successful_reconfiguration() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(Some("Old error".to_string()));
        let configured = RwSignal::new(false);
        let cb = Callback::new(move |()| configured.set(true));

        let success = execute_key_submission(
            "new_valid_tmdb_key_9999",
            is_submitting,
            error_message,
            Some(cb),
            |req| async move {
                assert_eq!(req.api_key, "new_valid_tmdb_key_9999");
                SubmitKeyResult::Success(ConfigResponse {
                    is_configured: true,
                })
            },
        )
        .await;

        assert!(success);
        assert_eq!(error_message.get(), None);
        assert!(configured.get());
        assert!(!is_submitting.get());
    }

    #[tokio::test]
    async fn handles_invalid_key_error_response() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);
        let configured = RwSignal::new(false);
        let cb = Callback::new(move |()| configured.set(true));

        let success = execute_key_submission(
            "bad_key",
            is_submitting,
            error_message,
            Some(cb),
            |_req| async { SubmitKeyResult::ApiError(400, None) },
        )
        .await;

        assert!(!success);
        assert_eq!(
            error_message.get(),
            Some("Invalid TMDB API key, please verify".to_string())
        );
        assert!(!configured.get());
    }

    #[tokio::test]
    async fn handles_504_gateway_timeout() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);

        let success = execute_key_submission(
            "key_timeout",
            is_submitting,
            error_message,
            None,
            |_req| async { SubmitKeyResult::ApiError(504, None) },
        )
        .await;

        assert!(!success);
        assert_eq!(
            error_message.get(),
            Some("TMDB validation timed out, please try again".to_string())
        );
    }

    #[tokio::test]
    async fn handles_502_bad_gateway() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);

        let success = execute_key_submission(
            "key_502",
            is_submitting,
            error_message,
            None,
            |_req| async { SubmitKeyResult::ApiError(502, None) },
        )
        .await;

        assert!(!success);
        assert_eq!(
            error_message.get(),
            Some("TMDB validation service error, please try again later".to_string())
        );
    }

    #[tokio::test]
    async fn handles_network_error() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);

        let success = execute_key_submission(
            "key_network",
            is_submitting,
            error_message,
            None,
            |_req| async { SubmitKeyResult::NetworkError("Failed to reach server".to_string()) },
        )
        .await;

        assert!(!success);
        assert_eq!(
            error_message.get(),
            Some("Failed to reach server".to_string())
        );
    }
}

mod when_testing_scroll_lock_helpers {
    use frontend::components::settings::{lock_body_scroll, unlock_body_scroll};

    #[test]
    fn lock_and_unlock_body_scroll_succeeds_without_panicking() {
        lock_body_scroll();
        unlock_body_scroll();
    }
}
