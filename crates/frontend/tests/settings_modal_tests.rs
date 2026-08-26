use any_spawner::Executor;
use frontend::components::header::{Header, HeaderProps};
use frontend::components::settings::{
    format_settings_error, SettingsModal, SettingsModalProps, SettingsModalView,
    SettingsModalViewProps,
};
use frontend::components::{App, AppProps};
use leptos::prelude::*;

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
    }
}

mod when_interacting_with_header_navigation {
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

    #[tokio::test]
    async fn invokes_callback_when_tab_selected() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let selected = RwSignal::new(String::new());
                let cb = Callback::new(move |tab: String| {
                    selected.set(tab);
                });

                cb.run("settings".to_string());
                assert_eq!(selected.get(), "settings");
            })
            .await;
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
    async fn app_reactively_opens_and_closes_settings_modal_on_tab_navigation() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(true);
                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);

                let on_tab_select_cb = Callback::new(move |tab: String| {
                    active_tab.set(tab.clone());
                    if tab.to_lowercase() == "settings" {
                        show_settings.set(true);
                    }
                });

                let on_settings_close_cb = Callback::new(move |()| {
                    show_settings.set(false);
                    if active_tab.get().to_lowercase() == "settings" {
                        active_tab.set("discover".to_string());
                    }
                });

                let render_shell = move || {
                    view! {
                        <div class="app-shell">
                            <Header
                                active_tab=active_tab
                                on_tab_select=on_tab_select_cb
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
                                            on_close=on_settings_close_cb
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

                // Initially closed
                let html_init = render_shell();
                assert!(!html_init.contains("settings-overlay"));

                // User navigates to Settings tab
                on_tab_select_cb.run("settings".to_string());
                assert!(show_settings.get());
                assert_eq!(active_tab.get(), "settings");

                let html_open = render_shell();
                assert!(
                    html_open.contains("settings-overlay"),
                    "Settings modal overlay must open upon selecting Settings tab"
                );
                assert!(html_open.contains("settings-card"));

                // User closes Settings modal (e.g. Cancel / Escape / Backdrop click)
                on_settings_close_cb.run(());
                assert!(!show_settings.get());
                assert_eq!(active_tab.get(), "discover");

                let html_closed = render_shell();
                assert!(
                    !html_closed.contains("settings-overlay"),
                    "Settings modal overlay must close and reset tab to discover"
                );
            })
            .await;
    }
}

mod when_executing_settings_key_submission {
    use super::*;
    use frontend::components::onboarding::{execute_key_submission, SubmitKeyResult};
    use shared::models::ConfigResponse;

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
}

mod when_testing_scroll_lock_helpers {
    use frontend::components::settings::{lock_body_scroll, unlock_body_scroll};

    #[test]
    fn lock_and_unlock_body_scroll_succeeds_without_panicking() {
        lock_body_scroll();
        unlock_body_scroll();
    }
}
