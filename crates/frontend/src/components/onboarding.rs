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
    if let Some(custom_error_message) = custom_message {
        let trimmed = custom_error_message.trim();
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

/// Sends the TMDB API key request to `/api/v1/config`.
pub async fn send_config_request(request_body: TmdbKeyRequest) -> SubmitKeyResult {
    match Request::post("/api/v1/config").json(&request_body) {
        Ok(request) => match request.send().await {
            Ok(response) => {
                if response.ok() {
                    match response.json::<ConfigResponse>().await {
                        Ok(config) => SubmitKeyResult::Success(config),
                        Err(error) => SubmitKeyResult::NetworkError(format!("JSON error: {error}")),
                    }
                } else {
                    SubmitKeyResult::ApiError(response.status(), None)
                }
            }
            Err(error) => SubmitKeyResult::NetworkError(error.to_string()),
        },
        Err(error) => SubmitKeyResult::NetworkError(error.to_string()),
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
    let key_value = raw_key.trim().to_string();
    if key_value.is_empty() {
        error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
        return false;
    }

    is_submitting.set(true);
    error_message.set(None);

    let result = api_post(TmdbKeyRequest { api_key: key_value }).await;
    is_submitting.set(false);

    match result {
        SubmitKeyResult::Success(config) => {
            if config.is_configured {
                if let Some(callback) = on_configured {
                    callback.run(());
                }
                true
            } else {
                error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
                false
            }
        }
        SubmitKeyResult::ApiError(status, custom_error_message) => {
            let message = if status == 400 {
                "Invalid TMDB API key, please verify".to_string()
            } else {
                format_onboarding_error(Some(status), custom_error_message.as_deref())
            };
            error_message.set(Some(message));
            false
        }
        SubmitKeyResult::NetworkError(error) => {
            error_message.set(Some(format_onboarding_error(None, Some(&error))));
            false
        }
    }
}

/// Presentational view for the onboarding modal that binds reactive signals to DOM elements.
#[component]
pub fn OnboardingModalView(
    api_key: RwSignal<String>,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    #[prop(optional)] on_submit: Option<Callback<leptos::web_sys::SubmitEvent>>,
) -> impl IntoView {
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

                <form
                    class="onboarding-form"
                    on:submit=move |event| {
                        if let Some(handler) = on_submit {
                            handler.run(event);
                        }
                    }
                >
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
                            on:input=move |event| api_key.set(event_target_value(&event))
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

/// Onboarding modal component that prompts the user for their TMDB API key on first launch.
#[component]
pub fn OnboardingModal(#[prop(optional)] on_configured: Option<Callback<()>>) -> impl IntoView {
    let api_key = RwSignal::new(String::new());
    let is_submitting = RwSignal::new(false);
    let error_message = RwSignal::new(None::<String>);

    let handle_submit = Callback::new(move |event: leptos::web_sys::SubmitEvent| {
        event.prevent_default();
        let current_key = api_key.get();
        leptos::task::spawn_local(async move {
            execute_key_submission(
                &current_key,
                is_submitting,
                error_message,
                on_configured,
                send_config_request,
            )
            .await;
        });
    });

    view! {
        <OnboardingModalView
            api_key=api_key
            is_submitting=is_submitting
            error_message=error_message
            on_submit=handle_submit
        />
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    mod when_rendering_onboarding_modal_view {
        use super::*;

        #[tokio::test]
        async fn renders_onboarding_modal_view_error_state_reactively() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let api_key = RwSignal::new(String::new());
                    let is_submitting = RwSignal::new(false);
                    let error_message = RwSignal::new(None::<String>);

                    let render = move || {
                        OnboardingModalView(OnboardingModalViewProps {
                            api_key,
                            is_submitting,
                            error_message,
                            on_submit: None,
                        })
                        .into_view()
                        .to_html()
                    };

                    assert!(render().contains("hidden"));
                    error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
                    let html = render();
                    assert!(!html.contains("class=\"onboarding-error hidden\""));
                    assert!(html.contains("Invalid TMDB API key, please verify"));

                    // Test submitting state
                    is_submitting.set(true);
                    let html_submitting = render();
                    assert!(html_submitting.contains("disabled"));
                    assert!(
                        html_submitting.contains("Validating &amp; Saving...")
                            || html_submitting.contains("Validating & Saving...")
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn renders_onboarding_modal_component() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let configured = RwSignal::new(false);
                    let configured_callback = Callback::new(move |()| configured.set(true));

                    let html = OnboardingModal(OnboardingModalProps {
                        on_configured: Some(configured_callback),
                    })
                    .into_view()
                    .to_html();

                    assert!(html.contains("onboarding-overlay"));
                    assert!(html.contains("onboarding-card"));
                    assert!(html.contains("FIRST-RUN SETUP"));
                })
                .await;
        }

        #[tokio::test]
        async fn renders_onboarding_modal_component_without_callback() {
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

                    assert!(html.contains("onboarding-overlay"));
                    assert!(html.contains("onboarding-card"));
                    assert!(html.contains("FIRST-RUN SETUP"));
                    assert!(
                        html.contains("Save &amp; Continue") || html.contains("Save & Continue")
                    );
                })
                .await;
        }

        #[test]
        fn test_format_onboarding_error_cases() {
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
                format_onboarding_error(Some(403), None),
                "Failed to validate TMDB API key (HTTP 403)"
            );
            assert_eq!(
                format_onboarding_error(None, None),
                "Network error during validation, please check your connection"
            );
            assert_eq!(
                format_onboarding_error(None, Some("Custom error")),
                "Custom error"
            );
            assert_eq!(
                format_onboarding_error(Some(500), Some("   ")),
                "Failed to validate TMDB API key (HTTP 500)"
            );
        }

        #[tokio::test]
        async fn test_execute_key_submission_all_results() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let is_submitting = RwSignal::new(false);
                    let error_message = RwSignal::new(None::<String>);
                    let configured = RwSignal::new(false);
                    let configured_callback = Callback::new(move |()| configured.set(true));

                    // Empty key
                    let empty_key_result = execute_key_submission(
                        "   ",
                        is_submitting,
                        error_message,
                        Some(configured_callback),
                        |_request| async {
                            SubmitKeyResult::Success(ConfigResponse {
                                is_configured: true,
                            })
                        },
                    )
                    .await;
                    assert!(!empty_key_result);
                    assert!(!is_submitting.get());
                    assert!(error_message.get().is_some());

                    // Success is_configured = true
                    let valid_key_result = execute_key_submission(
                        "valid_key",
                        is_submitting,
                        error_message,
                        Some(configured_callback),
                        |_request| async {
                            SubmitKeyResult::Success(ConfigResponse {
                                is_configured: true,
                            })
                        },
                    )
                    .await;
                    assert!(valid_key_result);
                    assert!(configured.get());

                    // Success is_configured = false
                    let unconfigured_result = execute_key_submission(
                        "key",
                        is_submitting,
                        error_message,
                        None,
                        |_request| async {
                            SubmitKeyResult::Success(ConfigResponse {
                                is_configured: false,
                            })
                        },
                    )
                    .await;
                    assert!(!unconfigured_result);

                    // ApiError 400
                    let bad_request_result = execute_key_submission(
                        "bad_key",
                        is_submitting,
                        error_message,
                        None,
                        |_request| async { SubmitKeyResult::ApiError(400, None) },
                    )
                    .await;
                    assert!(!bad_request_result);

                    // ApiError 500
                    let server_error_result = execute_key_submission(
                        "err_key",
                        is_submitting,
                        error_message,
                        None,
                        |_request| async {
                            SubmitKeyResult::ApiError(500, Some("Server Error".to_string()))
                        },
                    )
                    .await;
                    assert!(!server_error_result);

                    // NetworkError
                    let network_error_result = execute_key_submission(
                        "net_key",
                        is_submitting,
                        error_message,
                        None,
                        |_request| async {
                            SubmitKeyResult::NetworkError("Connection refused".to_string())
                        },
                    )
                    .await;
                    assert!(!network_error_result);
                })
                .await;
        }
    }
}
