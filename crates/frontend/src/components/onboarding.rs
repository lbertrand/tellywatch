use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{ConfigResponse, TmdbKeyRequest};

/// Result of sending a TMDB API key configuration request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitKeyResult {
    /// Server accepted the key and confirmed configuration.
    Success(ConfigResponse),
    /// Server responded with an HTTP error status code.
    ApiError(u16, Option<String>),
    /// Network or serialization error occurred.
    NetworkError(String),
}

/// Formats API or network errors into human-readable messages for the onboarding modal.
pub fn format_onboarding_error(status: Option<u16>, custom_message: Option<&str>) -> String {
    if let Some(msg) = custom_message {
        let trimmed = msg.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    match status {
        Some(400) => "Invalid TMDB API key, please verify".to_string(),
        Some(504) => "TMDB validation timed out, please try again".to_string(),
        Some(502) => "TMDB validation service error, please try again later".to_string(),
        Some(code) => format!("Failed to validate TMDB API key (HTTP {code})"),
        None => "Network error during validation, please check your connection".to_string(),
    }
}

/// Core submission logic that manages reactive state transitions for API key validation.
pub async fn execute_key_submission<F, Fut>(
    raw_key: &str,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    on_configured: Option<Callback<()>>,
    api_post: F,
) -> bool
where
    F: FnOnce(TmdbKeyRequest) -> Fut,
    Fut: std::future::Future<Output = SubmitKeyResult>,
{
    let key_val = raw_key.trim().to_string();
    if key_val.is_empty() {
        error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
        return false;
    }

    is_submitting.set(true);
    error_message.set(None);

    let result = api_post(TmdbKeyRequest { api_key: key_val }).await;
    is_submitting.set(false);

    match result {
        SubmitKeyResult::Success(config) => {
            if config.is_configured {
                if let Some(cb) = on_configured {
                    cb.run(());
                }
                true
            } else {
                error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
                false
            }
        }
        SubmitKeyResult::ApiError(status, custom_msg) => {
            let msg = if status == 400 {
                "Invalid TMDB API key, please verify".to_string()
            } else {
                format_onboarding_error(Some(status), custom_msg.as_deref())
            };
            error_message.set(Some(msg));
            false
        }
        SubmitKeyResult::NetworkError(err) => {
            error_message.set(Some(format_onboarding_error(None, Some(&err))));
            false
        }
    }
}

/// Onboarding modal component that prompts the user for their TMDB API key on first launch.
#[component]
pub fn OnboardingModal(#[prop(optional)] on_configured: Option<Callback<()>>) -> impl IntoView {
    let api_key = RwSignal::new(String::new());
    let is_submitting = RwSignal::new(false);
    let error_message = RwSignal::new(None::<String>);

    let handle_submit = move |ev: leptos::web_sys::SubmitEvent| {
        ev.prevent_default();
        let current_key = api_key.get();
        leptos::task::spawn_local(async move {
            execute_key_submission(
                &current_key,
                is_submitting,
                error_message,
                on_configured,
                |req_body| async move {
                    match Request::post("/api/v1/config").json(&req_body) {
                        Ok(req) => match req.send().await {
                            Ok(resp) => {
                                if resp.ok() {
                                    match resp.json::<ConfigResponse>().await {
                                        Ok(config) => SubmitKeyResult::Success(config),
                                        Err(err) => SubmitKeyResult::NetworkError(format!(
                                            "JSON error: {err}"
                                        )),
                                    }
                                } else {
                                    SubmitKeyResult::ApiError(resp.status(), None)
                                }
                            }
                            Err(err) => SubmitKeyResult::NetworkError(err.to_string()),
                        },
                        Err(err) => SubmitKeyResult::NetworkError(err.to_string()),
                    }
                },
            )
            .await;
        });
    };

    view! {
        <div class="onboarding-overlay" role="dialog" aria-modal="true" aria-labelledby="onboarding-title">
            <div class="onboarding-card">
                <div class="onboarding-header">
                    <div class="onboarding-badge">"FIRST-RUN SETUP"</div>
                    <h2 id="onboarding-title" class="onboarding-title">"Welcome to WarpStream"</h2>
                    <p class="onboarding-subtitle">
                        "WarpStream requires a free TMDB API key to search UK programmes, fetch cast details, and track broadcast schedules with rich metadata."
                    </p>
                </div>

                <form class="onboarding-form" on:submit=handle_submit>
                    <div class="form-group">
                        <label for="tmdb-api-key-input" class="form-label">
                            "TMDB API Key"
                        </label>
                        <input
                            id="tmdb-api-key-input"
                            type="text"
                            class="form-input onboarding-input"
                            placeholder="Enter your TMDB API Key (v3 auth)..."
                            autocomplete="off"
                            disabled=move || is_submitting.get()
                            prop:value=move || api_key.get()
                            on:input=move |ev| api_key.set(event_target_value(&ev))
                        />
                        <span class="form-hint">
                            "Don't have a key? "
                            <a
                                href="https://www.themoviedb.org/settings/api"
                                target="_blank"
                                rel="noopener noreferrer"
                                class="form-link"
                            >
                                "Get a free TMDB API key"
                            </a>
                            " (stored locally in ~/.warpstream/warpstream.toml)."
                        </span>
                    </div>

                    <div
                        class="onboarding-error"
                        class:hidden=move || error_message.get().is_none()
                        role="alert"
                    >
                        <span class="error-icon">"⚠️"</span>
                        <span class="error-text">
                            {move || error_message.get().unwrap_or_default()}
                        </span>
                    </div>

                    <div class="form-actions">
                        <button
                            type="submit"
                            class="onboarding-btn onboarding-btn-primary"
                            disabled=move || is_submitting.get()
                        >
                            <span class="btn-text" class:hidden=move || is_submitting.get()>
                                "Save & Continue"
                            </span>
                            <span class="btn-loading-content" class:hidden=move || !is_submitting.get()>
                                <span class="spinner"></span>
                                "Validating & Saving..."
                            </span>
                        </button>
                    </div>
                </form>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    mod when_executing_key_submission {
        use super::*;

        #[tokio::test]
        async fn rejects_empty_key_without_calling_api_and_sets_mandated_error() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let is_submitting = RwSignal::new(false);
            let error_message = RwSignal::new(None::<String>);
            let callback_called = RwSignal::new(false);
            let cb = Callback::new(move |()| callback_called.set(true));

            let mut api_invoked = false;
            let success =
                execute_key_submission("", is_submitting, error_message, Some(cb), |_req| {
                    api_invoked = true;
                    async {
                        SubmitKeyResult::Success(ConfigResponse {
                            is_configured: true,
                        })
                    }
                })
                .await;

            assert!(!success, "Empty submission must return false");
            assert!(!api_invoked, "API must not be called for empty input");
            assert_eq!(
                is_submitting.get(),
                false,
                "is_submitting must remain false"
            );
            assert_eq!(
                error_message.get(),
                Some("Invalid TMDB API key, please verify".to_string())
            );
            assert_eq!(
                callback_called.get(),
                false,
                "Callback must not be triggered"
            );
        }

        #[tokio::test]
        async fn rejects_whitespace_only_key_without_calling_api() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let is_submitting = RwSignal::new(false);
            let error_message = RwSignal::new(None::<String>);

            let success = execute_key_submission(
                "   \t  \n ",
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
        async fn handles_successful_key_validation_triggers_callback_and_clears_loading() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let is_submitting = RwSignal::new(false);
            let error_message = RwSignal::new(Some("Old error".to_string()));
            let callback_called = RwSignal::new(false);
            let cb = Callback::new(move |()| callback_called.set(true));

            let success = execute_key_submission(
                "  valid_tmdb_key_12345  ",
                is_submitting,
                error_message,
                Some(cb),
                |req| async move {
                    assert_eq!(req.api_key, "valid_tmdb_key_12345");
                    SubmitKeyResult::Success(ConfigResponse {
                        is_configured: true,
                    })
                },
            )
            .await;

            assert!(success, "Valid submission must succeed");
            assert_eq!(
                is_submitting.get(),
                false,
                "Loading state must reset to false"
            );
            assert_eq!(error_message.get(), None, "Error message must be cleared");
            assert_eq!(
                callback_called.get(),
                true,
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
            let cb = Callback::new(move |()| callback_called.set(true));

            let success = execute_key_submission(
                "unverified_key",
                is_submitting,
                error_message,
                Some(cb),
                |_req| async {
                    SubmitKeyResult::Success(ConfigResponse {
                        is_configured: false,
                    })
                },
            )
            .await;

            assert!(!success);
            assert_eq!(is_submitting.get(), false);
            assert_eq!(
                error_message.get(),
                Some("Invalid TMDB API key, please verify".to_string())
            );
            assert_eq!(callback_called.get(), false);
        }

        #[tokio::test]
        async fn handles_400_bad_request_with_mandated_inline_error_and_keeps_modal_open() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let is_submitting = RwSignal::new(false);
            let error_message = RwSignal::new(None);
            let callback_called = RwSignal::new(false);
            let cb = Callback::new(move |()| callback_called.set(true));

            let success = execute_key_submission(
                "invalid_tmdb_key",
                is_submitting,
                error_message,
                Some(cb),
                |_req| async { SubmitKeyResult::ApiError(400, None) },
            )
            .await;

            assert!(!success);
            assert_eq!(is_submitting.get(), false);
            assert_eq!(
                error_message.get(),
                Some("Invalid TMDB API key, please verify".to_string())
            );
            assert_eq!(callback_called.get(), false);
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
                |_req| async { SubmitKeyResult::ApiError(504, None) },
            )
            .await;

            assert!(!success);
            assert_eq!(is_submitting.get(), false);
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
                |_req| async { SubmitKeyResult::ApiError(502, None) },
            )
            .await;

            assert!(!success);
            assert_eq!(is_submitting.get(), false);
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
                |_req| async {
                    SubmitKeyResult::NetworkError("Connection refused by host".to_string())
                },
            )
            .await;

            assert!(!success);
            assert_eq!(is_submitting.get(), false);
            assert_eq!(
                error_message.get(),
                Some("Connection refused by host".to_string())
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
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = OnboardingModal(OnboardingModalProps {
                        on_configured: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("onboarding-overlay"),
                        "Modal must render onboarding-overlay container"
                    );
                    assert!(
                        html.contains("onboarding-card"),
                        "Modal must render onboarding-card dialog"
                    );
                    assert!(
                        html.contains("FIRST-RUN SETUP"),
                        "Modal must render FIRST-RUN SETUP badge"
                    );
                    assert!(
                        html.contains("Welcome to WarpStream"),
                        "Modal must render welcome heading"
                    );
                    assert!(
                        html.contains("TMDB API Key"),
                        "Modal must render TMDB API Key prompt label"
                    );
                    assert!(
                        html.contains("https://www.themoviedb.org/settings/api"),
                        "Modal must render link to TMDB API key settings"
                    );
                    assert!(
                        html.contains("Save &amp; Continue") || html.contains("Save & Continue"),
                        "Modal must render submit button text"
                    );
                    assert!(
                        html.contains("~/.warpstream/warpstream.toml"),
                        "Modal must mention local configuration file path"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn renders_onboarding_modal_with_callback() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let configured = RwSignal::new(false);
                    let cb = Callback::new(move |()| {
                        configured.set(true);
                    });

                    let html = OnboardingModal(OnboardingModalProps {
                        on_configured: Some(cb),
                    })
                    .into_view()
                    .to_html();

                    assert!(html.contains("onboarding-overlay"));
                    assert_eq!(configured.get(), false);
                })
                .await;
        }
    }
}
