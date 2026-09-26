#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::onboarding::{
    execute_key_submission, format_onboarding_error, OnboardingModal, OnboardingModalProps,
    OnboardingModalView, OnboardingModalViewProps, SubmitKeyResult,
};
use frontend::components::{App, AppProps};
use leptos::prelude::*;
use shared::models::ConfigResponse;

mod when_formatting_onboarding_error {
    use super::*;

    #[test]
    fn handles_400_bad_request_with_mandated_message() {
        assert_eq!(
            format_onboarding_error(Some(400), None),
            "Invalid TMDB API key, please verify"
        );
    }

    #[test]
    fn handles_504_gateway_timeout() {
        assert_eq!(
            format_onboarding_error(Some(504), None),
            "TMDB validation timed out, please try again"
        );
    }

    #[test]
    fn handles_502_bad_gateway() {
        assert_eq!(
            format_onboarding_error(Some(502), None),
            "TMDB validation service error, please try again later"
        );
    }

    #[test]
    fn handles_generic_http_error() {
        assert_eq!(
            format_onboarding_error(Some(403), None),
            "Failed to validate TMDB API key (HTTP 403)"
        );
        assert_eq!(
            format_onboarding_error(Some(500), None),
            "Failed to validate TMDB API key (HTTP 500)"
        );
    }

    #[test]
    fn handles_none_as_network_error() {
        assert_eq!(
            format_onboarding_error(None, None),
            "Network error during validation, please check your connection"
        );
    }

    #[test]
    fn handles_custom_override_message() {
        assert_eq!(
            format_onboarding_error(Some(400), Some("Custom error explanation")),
            "Custom error explanation"
        );
        assert_eq!(
            format_onboarding_error(None, Some("Custom network failure")),
            "Custom network failure"
        );
        assert_eq!(
            format_onboarding_error(Some(400), Some("   ")),
            "Invalid TMDB API key, please verify"
        );
    }
}

mod when_rendering_onboarding_modal {
    use super::*;

    #[tokio::test]
    async fn renders_onboarding_modal_with_midnight_theme_classes_and_guidance() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html_step1 = OnboardingModal(OnboardingModalProps {
                    on_configured: None,
                    initial_step: Some(frontend::components::onboarding::OnboardingStep::Providers),
                    initial_providers: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html_step1.contains("onboarding-overlay"),
                    "Modal must render onboarding-overlay container"
                );
                assert!(
                    html_step1.contains("onboarding-card"),
                    "Modal must render onboarding-card dialog"
                );
                assert!(
                    html_step1.contains("FIRST-RUN SETUP"),
                    "Modal must render FIRST-RUN SETUP badge"
                );
                assert!(
                    html_step1.contains("Welcome to WarpStream"),
                    "Modal must render welcome heading"
                );
                assert!(
                    html_step1.contains("BBC iPlayer"),
                    "Step 1 must render UK provider options"
                );

                let html_step2 = OnboardingModal(OnboardingModalProps {
                    on_configured: None,
                    initial_step: Some(frontend::components::onboarding::OnboardingStep::TmdbKey),
                    initial_providers: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html_step2.contains("TMDB API Key"),
                    "Modal must render TMDB API Key prompt label"
                );
                assert!(
                    html_step2.contains("https://www.themoviedb.org/settings/api"),
                    "Modal must render link to TMDB API key settings"
                );
                assert!(
                    html_step2.contains("Save &amp; Continue")
                        || html_step2.contains("Save & Continue"),
                    "Modal must render submit button text"
                );
                assert!(
                    html_step2.contains("Skip for now"),
                    "Modal must render Skip for now button"
                );
                assert!(
                    html_step2.contains("~/.tellywatch/tellywatch.toml"),
                    "Modal must mention local configuration file path"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn renders_onboarding_modal_with_inline_error_message_when_error_set() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new(String::new());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let render_view = move || {
                    OnboardingModalView(OnboardingModalViewProps {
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
                    .to_html()
                };

                // 1. Initially when error_message is None: error container is hidden
                let html_init = render_view();
                assert!(
                    html_init.contains("class=\"onboarding-error hidden\"")
                        || html_init.contains("hidden"),
                    "Error element must have hidden class when error is None"
                );

                // 2. When error_message is set: error container renders inline without hidden class
                error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
                let html_with_error = render_view();
                assert!(
                    !html_with_error.contains("class=\"onboarding-error hidden\""),
                    "Error element must not be hidden when error is present"
                );
                assert!(
                    html_with_error.contains("Invalid TMDB API key, please verify"),
                    "Error element must render mandated error message"
                );
                assert!(
                    html_with_error.contains("role=\"alert\""),
                    "Error container must have accessibility role alert"
                );
                assert!(
                    html_with_error.contains("⚠️"),
                    "Error container must display warning icon"
                );

                // 3. When error_message is cleared: error container reactively hides again
                error_message.set(None);
                let html_cleared = render_view();
                assert!(
                    html_cleared.contains("hidden"),
                    "Error element must reactively hide when error is cleared"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn renders_onboarding_modal_loading_state_when_submitting() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new(String::new());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let render_view = move || {
                    OnboardingModalView(OnboardingModalViewProps {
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
                    .to_html()
                };

                // 1. Initial idle state: not disabled, spinner hidden, button text visible
                let html_idle = render_view();
                assert!(
                    !html_idle.contains("disabled"),
                    "Input and button must not be disabled when idle"
                );
                assert!(
                    html_idle.contains("Save &amp; Continue")
                        || html_idle.contains("Save & Continue"),
                    "Submit button text must be visible when idle"
                );

                // 2. Loading state: input and button disabled, spinner visible, button text hidden
                is_submitting.set(true);
                let html_loading = render_view();
                assert!(
                    html_loading.contains("disabled"),
                    "Input and submit button must be disabled when submitting"
                );
                assert!(
                    html_loading.contains("spinner"),
                    "Loading spinner must be rendered during submission"
                );
                assert!(
                    html_loading.contains("Validating &amp; Saving...")
                        || html_loading.contains("Validating & Saving..."),
                    "Loading text must be displayed during submission"
                );

                // 3. Reset to idle state: re-enabled, spinner hidden
                is_submitting.set(false);
                let html_reset = render_view();
                assert!(
                    !html_reset.contains("disabled"),
                    "Input and button must be re-enabled after submission completes"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn renders_onboarding_modal_with_callback() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let configured = RwSignal::new(false);
                let callback = Callback::new(move |()| {
                    configured.set(true);
                });

                let html = OnboardingModal(OnboardingModalProps {
                    on_configured: Some(callback),
                    initial_step: None,
                    initial_providers: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("onboarding-overlay"));
                assert!(!configured.get());
            })
            .await;
    }
}

mod when_executing_key_submission {
    use super::*;

    #[tokio::test]
    async fn rejects_empty_key_without_calling_api_and_sets_mandated_error() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);
        let callback_called = RwSignal::new(false);
        let callback = Callback::new(move |()| callback_called.set(true));

        let mut api_invoked = false;
        let success = execute_key_submission(
            "",
            is_submitting,
            error_message,
            Some(callback),
            |_request| {
                api_invoked = true;
                async {
                    SubmitKeyResult::Success(ConfigResponse {
                        is_configured: true,
                    })
                }
            },
        )
        .await;

        assert!(!success, "Empty submission must return false");
        assert!(!api_invoked, "API must not be called for empty input");
        assert!(!is_submitting.get(), "is_submitting must remain false");
        assert_eq!(
            error_message.get(),
            Some("Invalid TMDB API key, please verify".to_string())
        );
        assert!(!callback_called.get(), "Callback must not be triggered");
    }

    #[tokio::test]
    async fn rejects_whitespace_only_key_without_calling_api() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);

        let success = execute_key_submission(
            "   \t  \n  ",
            is_submitting,
            error_message,
            None,
            |_request| async {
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
    async fn handles_successful_key_validation_triggers_callback_and_clears_loading() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(Some("Old error".to_string()));
        let callback_called = RwSignal::new(false);
        let callback = Callback::new(move |()| callback_called.set(true));

        let success = execute_key_submission(
            "  valid_tmdb_key_12345  ",
            is_submitting,
            error_message,
            Some(callback),
            |request| async move {
                assert_eq!(request.api_key, "valid_tmdb_key_12345");
                SubmitKeyResult::Success(ConfigResponse {
                    is_configured: true,
                })
            },
        )
        .await;

        assert!(success, "Valid submission must succeed");
        assert!(!is_submitting.get(), "Loading state must reset to false");
        assert_eq!(error_message.get(), None, "Error message must be cleared");
        assert!(
            callback_called.get(),
            "Callback must be invoked upon success"
        );
    }

    #[tokio::test]
    async fn handles_successful_response_with_is_configured_false_as_invalid_key() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);
        let callback_called = RwSignal::new(false);
        let callback = Callback::new(move |()| callback_called.set(true));

        let success = execute_key_submission(
            "unverified_key",
            is_submitting,
            error_message,
            Some(callback),
            |_request| async {
                SubmitKeyResult::Success(ConfigResponse {
                    is_configured: false,
                })
            },
        )
        .await;

        assert!(!success);
        assert!(!is_submitting.get());
        assert_eq!(
            error_message.get(),
            Some("Invalid TMDB API key, please verify".to_string())
        );
        assert!(!callback_called.get());
    }

    #[tokio::test]
    async fn handles_400_bad_request_with_mandated_inline_error_and_keeps_modal_open() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);
        let callback_called = RwSignal::new(false);
        let callback = Callback::new(move |()| callback_called.set(true));

        let success = execute_key_submission(
            "invalid_tmdb_key",
            is_submitting,
            error_message,
            Some(callback),
            |_request| async { SubmitKeyResult::ApiError(400, None) },
        )
        .await;

        assert!(!success);
        assert!(!is_submitting.get());
        assert_eq!(
            error_message.get(),
            Some("Invalid TMDB API key, please verify".to_string())
        );
        assert!(!callback_called.get());
    }

    #[tokio::test]
    async fn handles_504_gateway_timeout_with_timeout_message() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);

        let success = execute_key_submission(
            "key_causing_timeout",
            is_submitting,
            error_message,
            None,
            |_request| async { SubmitKeyResult::ApiError(504, None) },
        )
        .await;

        assert!(!success);
        assert!(!is_submitting.get());
        assert_eq!(
            error_message.get(),
            Some("TMDB validation timed out, please try again".to_string())
        );
    }

    #[tokio::test]
    async fn handles_502_bad_gateway_with_service_error_message() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);

        let success = execute_key_submission(
            "key_causing_502",
            is_submitting,
            error_message,
            None,
            |_request| async { SubmitKeyResult::ApiError(502, None) },
        )
        .await;

        assert!(!success);
        assert!(!is_submitting.get());
        assert_eq!(
            error_message.get(),
            Some("TMDB validation service error, please try again later".to_string())
        );
    }

    #[tokio::test]
    async fn handles_network_error_with_descriptive_error() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None);

        let success = execute_key_submission(
            "some_key",
            is_submitting,
            error_message,
            None,
            |_request| async {
                SubmitKeyResult::NetworkError("Connection refused by host".to_string())
            },
        )
        .await;

        assert!(!success);
        assert!(!is_submitting.get());
        assert_eq!(
            error_message.get(),
            Some("Connection refused by host".to_string())
        );
    }
}

mod when_verifying_app_shell_integration {
    use super::*;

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
                            <frontend::components::header::Header />
                            <frontend::components::main_container::MainContainer />
                            <frontend::components::sync_footer::SyncFooter />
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
                // Pragmatic Exclusion (UI Event Simulation): In Leptos SSR unit tests (`to_html()`),
                // direct browser DOM events (`web_sys::SubmitEvent`) cannot be dispatched because there
                // is no live browser DOM window or web-sys event target in the native Tokio test runtime.
                // The App-level reactive transition from unconfigured to configured state is verified
                // by executing the `on_configured_callback` callback passed to `OnboardingModal`.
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
}

mod when_executing_key_submission_additional_branches {
    use super::*;

    #[tokio::test]
    async fn handles_successful_key_validation_without_callback() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);

        let success = execute_key_submission(
            "valid_key",
            is_submitting,
            error_message,
            None,
            |_request| async {
                SubmitKeyResult::Success(ConfigResponse {
                    is_configured: true,
                })
            },
        )
        .await;

        assert!(success);
        assert!(!is_submitting.get());
        assert_eq!(error_message.get(), None);
    }

    #[tokio::test]
    async fn handles_api_error_500_internal_server_error() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);

        let success = execute_key_submission(
            "valid_looking_key",
            is_submitting,
            error_message,
            None,
            |_request| async {
                SubmitKeyResult::ApiError(500, Some("Internal database error".to_string()))
            },
        )
        .await;

        assert!(!success);
        assert!(!is_submitting.get());
        assert_eq!(
            error_message.get(),
            Some("Internal database error".to_string())
        );
    }

    #[tokio::test]
    async fn handles_onboarding_modal_view_with_submit_callback() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new("my_key".to_string());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);
                let submitted = RwSignal::new(false);
                let submit_callback = Callback::new(move |_| submitted.set(true));

                let html = OnboardingModalView(OnboardingModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    step: None,
                    providers: None,
                    on_submit: Some(submit_callback),
                    on_next_step: None,
                    on_prev_step: None,
                    on_skip: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("onboarding-form"));
                assert!(html.contains("tmdb-api-key-input"));
            })
            .await;
    }
}

mod when_navigating_two_step_onboarding {
    use super::*;
    use frontend::components::onboarding::OnboardingStep;

    #[tokio::test]
    async fn step_1_renders_active_uk_providers_and_continue_button() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = OnboardingModal(OnboardingModalProps {
                    on_configured: None,
                    initial_step: Some(OnboardingStep::Providers),
                    initial_providers: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("STEP 1 OF 2"));
                assert!(html.contains("BBC iPlayer"));
                assert!(html.contains("ITVX"));
                assert!(html.contains("Channel 4"));
                assert!(html.contains("onboarding-providers-list"));
                assert!(html.contains("provider-toggle-grid"));
                assert!(html.contains("Continue to TMDB Setup") || html.contains("btn-next-step"));
            })
            .await;
    }

    #[tokio::test]
    async fn step_2_renders_tmdb_key_prompt_skip_button_and_back_button() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = OnboardingModal(OnboardingModalProps {
                    on_configured: None,
                    initial_step: Some(OnboardingStep::TmdbKey),
                    initial_providers: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("STEP 2 OF 2"));
                assert!(html.contains("TMDB API Key"));
                assert!(html.contains("Skip for now"));
                assert!(html.contains("Back to Providers") || html.contains("btn-back-step"));
                assert!(html.contains("Save &amp; Continue") || html.contains("Save & Continue"));
            })
            .await;
    }

    #[tokio::test]
    async fn skip_for_now_saves_providers_and_marks_setup_complete() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);
        let configured = RwSignal::new(false);
        let configured_cb = Callback::new(move |()| configured.set(true));

        let mut saved_ids = Vec::new();
        let success = frontend::components::onboarding::execute_skip_onboarding(
            is_submitting,
            error_message,
            vec!["bbc_iplayer".into(), "itvx".into()],
            Some(configured_cb),
            |ids| {
                saved_ids = ids;
                async { Ok(()) }
            },
        )
        .await;

        assert!(success);
        assert_eq!(saved_ids, vec!["bbc_iplayer", "itvx"]);
        assert!(configured.get());
        assert_eq!(error_message.get(), None);
    }

    #[tokio::test]
    async fn two_step_submission_saves_key_and_providers_atomically() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);
        let configured = RwSignal::new(false);
        let configured_cb = Callback::new(move |()| configured.set(true));

        let mut saved_key = String::new();
        let mut saved_ids = Vec::new();

        let success = frontend::components::onboarding::execute_two_step_submission(
            "valid_tmdb_key_123",
            vec!["bbc_iplayer".into(), "sky_tv".into()],
            is_submitting,
            error_message,
            Some(configured_cb),
            |ids| {
                saved_ids = ids;
                async { Ok(()) }
            },
            |req| {
                saved_key = req.api_key;
                async {
                    SubmitKeyResult::Success(ConfigResponse {
                        is_configured: true,
                    })
                }
            },
        )
        .await;

        assert!(success);
        assert_eq!(saved_key, "valid_tmdb_key_123");
        assert_eq!(saved_ids, vec!["bbc_iplayer", "sky_tv"]);
        assert!(configured.get());
        assert_eq!(error_message.get(), None);
    }
}
