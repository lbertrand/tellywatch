use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{ConfigResponse, TmdbKeyRequest};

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

/// Onboarding modal component that prompts the user for their TMDB API key on first launch.
#[component]
pub fn OnboardingModal(
    #[prop(optional)] on_configured: Option<Callback<()>>,
    #[prop(optional)] initial_error: Option<String>,
    #[prop(optional)] initial_submitting: Option<bool>,
    #[prop(optional)] initial_key: Option<String>,
) -> impl IntoView {
    let api_key = RwSignal::new(initial_key.unwrap_or_default());
    let is_submitting = RwSignal::new(initial_submitting.unwrap_or(false));
    let error_message = RwSignal::new(initial_error);

    let handle_submit = move |ev: leptos::web_sys::SubmitEvent| {
        ev.prevent_default();
        let key_val = api_key.get().trim().to_string();
        if key_val.is_empty() {
            error_message.set(Some("Invalid TMDB API key, please verify".to_string()));
            return;
        }

        is_submitting.set(true);
        error_message.set(None);

        leptos::task::spawn_local(async move {
            let req_body = TmdbKeyRequest { api_key: key_val };
            match Request::post("/api/v1/config").json(&req_body) {
                Ok(req) => match req.send().await {
                    Ok(resp) => {
                        if resp.ok() {
                            match resp.json::<ConfigResponse>().await {
                                Ok(config) if config.is_configured => {
                                    is_submitting.set(false);
                                    if let Some(cb) = on_configured {
                                        cb.run(());
                                    }
                                }
                                _ => {
                                    is_submitting.set(false);
                                    error_message.set(Some(
                                        "Invalid TMDB API key, please verify".to_string(),
                                    ));
                                }
                            }
                        } else {
                            is_submitting.set(false);
                            let status = resp.status();
                            let msg = if status == 400 {
                                "Invalid TMDB API key, please verify".to_string()
                            } else {
                                format_onboarding_error(Some(status), None)
                            };
                            error_message.set(Some(msg));
                        }
                    }
                    Err(err) => {
                        is_submitting.set(false);
                        error_message.set(Some(format!("Connection error: {err}")));
                    }
                },
                Err(err) => {
                    is_submitting.set(false);
                    error_message.set(Some(format!("Serialization error: {err}")));
                }
            }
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
                        initial_error: None,
                        initial_submitting: None,
                        initial_key: None,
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
        async fn renders_onboarding_modal_with_inline_error_message_when_error_set() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let test_error = "Invalid TMDB API key, please verify".to_string();
                    let html = OnboardingModal(OnboardingModalProps {
                        on_configured: None,
                        initial_error: Some(test_error.clone()),
                        initial_submitting: None,
                        initial_key: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("onboarding-error"),
                        "Modal must render error container"
                    );
                    assert!(
                        html.contains("⚠️"),
                        "Modal error container must render alert icon"
                    );
                    assert!(
                        html.contains(&test_error),
                        "Modal must render inline error message text"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn renders_onboarding_modal_loading_state_when_submitting() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = OnboardingModal(OnboardingModalProps {
                        on_configured: None,
                        initial_error: None,
                        initial_submitting: Some(true),
                        initial_key: Some("valid_test_key_123".to_string()),
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("Validating &amp; Saving...")
                            || html.contains("Validating & Saving..."),
                        "Modal must render loading indicator text"
                    );
                    assert!(
                        html.contains("spinner"),
                        "Modal must render spinner element in loading state"
                    );
                    assert!(
                        html.contains("disabled"),
                        "Modal must disable controls during submission"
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
                        initial_error: None,
                        initial_submitting: None,
                        initial_key: None,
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
