use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{ConfigResponse, ProviderInfo, TmdbKeyRequest};

/// Represents the current active step in the 2-step onboarding sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnboardingStep {
    #[default]
    Providers,
    TmdbKey,
}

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

/// Sends enabled provider subscriptions to `/api/v1/config/subscriptions`.
pub async fn send_subscriptions_request(enabled_ids: Vec<String>) -> Result<(), String> {
    let req = shared::models::SubscriptionUpdateRequest {
        enabled_provider_ids: enabled_ids,
    };
    match Request::post("/api/v1/config/subscriptions").json(&req) {
        Ok(request) => match request.send().await {
            Ok(response) if response.ok() => Ok(()),
            Ok(response) => Err(format!("HTTP error {}", response.status())),
            Err(e) => Err(e.to_string()),
        },
        Err(e) => Err(e.to_string()),
    }
}

/// Handles skipping TMDB configuration in Step 2 while persisting active provider selections.
pub async fn execute_skip_onboarding<F, Fut>(
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    enabled_provider_ids: Vec<String>,
    on_configured: Option<Callback<()>>,
    save_subs_fn: F,
) -> bool
where
    F: FnOnce(Vec<String>) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    is_submitting.set(true);
    error_message.set(None);

    let result = save_subs_fn(enabled_provider_ids).await;
    is_submitting.set(false);

    match result {
        Ok(()) => {
            if let Some(cb) = on_configured {
                cb.run(());
            }
            true
        }
        Err(err) => {
            error_message.set(Some(format!("Failed to save subscriptions: {err}")));
            false
        }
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

    let result = api_post(TmdbKeyRequest {
        api_key: key_value,
    })
    .await;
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

/// Executes atomic two-step onboarding completion: validates TMDB key and persists subscriptions.
pub async fn execute_two_step_submission<FKey, FutKey, FSub, FutSub>(
    raw_key: &str,
    enabled_provider_ids: Vec<String>,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    on_configured: Option<Callback<()>>,
    save_subs_fn: FSub,
    api_post_key: FKey,
) -> bool
where
    FKey: FnOnce(TmdbKeyRequest) -> FutKey,
    FutKey: std::future::Future<Output = SubmitKeyResult>,
    FSub: FnOnce(Vec<String>) -> FutSub,
    FutSub: std::future::Future<Output = Result<(), String>>,
{
    let key_success = execute_key_submission(
        raw_key,
        is_submitting,
        error_message,
        None,
        api_post_key,
    )
    .await;

    if !key_success {
        return false;
    }

    is_submitting.set(true);
    let sub_result = save_subs_fn(enabled_provider_ids).await;
    is_submitting.set(false);

    match sub_result {
        Ok(()) => {
            if let Some(cb) = on_configured {
                cb.run(());
            }
            true
        }
        Err(err) => {
            error_message.set(Some(format!("Failed to save subscriptions: {err}")));
            false
        }
    }
}

/// Presentational view for the onboarding modal supporting 2-step setup sequence.
#[component]
pub fn OnboardingModalView(
    api_key: RwSignal<String>,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    #[prop(optional)] step: Option<RwSignal<OnboardingStep>>,
    #[prop(optional)] providers: Option<RwSignal<Vec<ProviderInfo>>>,
    #[prop(optional)] on_submit: Option<Callback<leptos::web_sys::SubmitEvent>>,
    #[prop(optional)] on_next_step: Option<Callback<()>>,
    #[prop(optional)] on_prev_step: Option<Callback<()>>,
    #[prop(optional)] on_skip: Option<Callback<()>>,
    #[prop(optional)] on_provider_toggle: Option<Callback<String>>,
) -> impl IntoView {
    let current_step = move || step.map(|s| s.get()).unwrap_or(OnboardingStep::TmdbKey);

    view! {
        <div class="onboarding-overlay" role="dialog" aria-modal="true" aria-labelledby="onboarding-title">
            <div class="onboarding-card">
                {move || {
                    match current_step() {
                        OnboardingStep::Providers => {
                            let provider_list = providers
                                .map(|p| p.get())
                                .unwrap_or_else(crate::components::settings::default_uk_providers);

                            view! {
                                <div class="onboarding-step-providers">
                                    <div class="onboarding-header">
                                        <div class="onboarding-badge">"FIRST-RUN SETUP (STEP 1 OF 2)"</div>
                                        <h2 id="onboarding-title" class="onboarding-title">"Welcome to WarpStream"</h2>
                                        <p class="onboarding-subtitle">
                                            "Select your active UK streaming and broadcast services to tailor your schedule."
                                        </p>
                                    </div>

                                    <div class="onboarding-providers-list" aria-label="UK Streaming Providers">
                                        {provider_list.into_iter().map(|provider| {
                                            let id = provider.id.clone();
                                            let name = provider.name.clone();
                                            let is_free_to_air = provider.provider_type == "free_to_air";
                                            let is_enabled = provider.is_enabled;
                                            let toggle_id = id.clone();

                                            view! {
                                                <div class="provider-card" class:enabled=is_enabled>
                                                    <div class="provider-info-wrap">
                                                        <span class="provider-name">{name.clone()}</span>
                                                        <span
                                                            class="provider-badge"
                                                            class:badge-free=is_free_to_air
                                                            class:badge-sub=!is_free_to_air
                                                        >
                                                            {if is_free_to_air { "Free-to-Air" } else { "Subscription" }}
                                                        </span>
                                                    </div>
                                                    <div class="provider-toggle-wrap">
                                                        <button
                                                            type="button"
                                                            role="switch"
                                                            aria-checked=is_enabled.to_string()
                                                            aria-label=format!("Toggle {}", name)
                                                            class="provider-switch"
                                                            class:active=is_enabled
                                                            on:click=move |_| {
                                                                if let Some(cb) = on_provider_toggle {
                                                                    cb.run(toggle_id.clone());
                                                                }
                                                            }
                                                        >
                                                            <span class="switch-handle" />
                                                        </button>
                                                    </div>
                                                </div>
                                            }
                                        }).collect::<Vec<_>>() }
                                    </div>

                                    <div class="form-actions onboarding-step-actions">
                                        <button
                                            type="button"
                                            class="onboarding-btn onboarding-btn-primary btn-next-step"
                                            on:click=move |_| {
                                                if let Some(cb) = on_next_step {
                                                    cb.run(());
                                                }
                                            }
                                        >
                                            "Continue to TMDB Setup"
                                        </button>
                                    </div>
                                </div>
                            }.into_any()
                        }
                        OnboardingStep::TmdbKey => {
                            view! {
                                <div class="onboarding-step-tmdb">
                                    <div class="onboarding-header">
                                        <div class="onboarding-badge">"FIRST-RUN SETUP (STEP 2 OF 2)"</div>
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

                                        <div class="form-actions onboarding-step-actions">
                                            {if step.is_some() {
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="onboarding-btn onboarding-btn-secondary btn-back-step"
                                                        disabled=move || is_submitting.get()
                                                        on:click=move |_| {
                                                            if let Some(cb) = on_prev_step {
                                                                cb.run(());
                                                            }
                                                        }
                                                    >
                                                        "Back to Providers"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="onboarding-btn onboarding-btn-secondary btn-skip-tmdb"
                                                        disabled=move || is_submitting.get()
                                                        on:click=move |_| {
                                                            if let Some(cb) = on_skip {
                                                                cb.run(());
                                                            }
                                                        }
                                                    >
                                                        "Skip for now"
                                                    </button>
                                                }.into_any()
                                            } else {
                                                view! { <span class="no-step-buttons" /> }.into_any()
                                            }}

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
                            }.into_any()
                        }
                    }
                }}
            </div>
        </div>
    }
}

/// 2-Step Onboarding modal component prompting user for active UK providers then TMDB API key.
#[component]
pub fn OnboardingModal(
    #[prop(optional)] on_configured: Option<Callback<()>>,
    #[prop(optional)] initial_step: Option<OnboardingStep>,
    #[prop(optional)] initial_providers: Option<Vec<ProviderInfo>>,
) -> impl IntoView {
    let step = RwSignal::new(initial_step.unwrap_or(OnboardingStep::Providers));
    let providers = RwSignal::new(
        initial_providers.unwrap_or_else(crate::components::settings::default_uk_providers),
    );
    let api_key = RwSignal::new(String::new());
    let is_submitting = RwSignal::new(false);
    let error_message = RwSignal::new(None::<String>);

    let on_next_step = Callback::new(move |()| {
        step.set(OnboardingStep::TmdbKey);
    });

    let on_prev_step = Callback::new(move |()| {
        step.set(OnboardingStep::Providers);
    });

    let on_provider_toggle = Callback::new(move |provider_id: String| {
        crate::components::settings::handle_provider_toggle_optimistic(&provider_id, providers);
    });

    let on_skip = Callback::new(move |()| {
        let current_providers = providers.get();
        let enabled_ids: Vec<String> = current_providers
            .into_iter()
            .filter(|p| p.is_enabled)
            .map(|p| p.id)
            .collect();

        leptos::task::spawn_local(async move {
            execute_skip_onboarding(
                is_submitting,
                error_message,
                enabled_ids,
                on_configured,
                send_subscriptions_request,
            )
            .await;
        });
    });

    let handle_submit = Callback::new(move |event: leptos::web_sys::SubmitEvent| {
        event.prevent_default();
        let current_key = api_key.get();
        let current_providers = providers.get();
        let enabled_ids: Vec<String> = current_providers
            .into_iter()
            .filter(|p| p.is_enabled)
            .map(|p| p.id)
            .collect();

        leptos::task::spawn_local(async move {
            execute_two_step_submission(
                &current_key,
                enabled_ids,
                is_submitting,
                error_message,
                on_configured,
                send_subscriptions_request,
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
            step=step
            providers=providers
            on_submit=handle_submit
            on_next_step=on_next_step
            on_prev_step=on_prev_step
            on_skip=on_skip
            on_provider_toggle=on_provider_toggle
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
                        initial_step: None,
                        initial_providers: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(html.contains("onboarding-overlay"));
                    assert!(html.contains("onboarding-card"));
                    assert!(html.contains("FIRST-RUN SETUP"));
                    assert!(html.contains("BBC iPlayer"));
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
                        initial_step: Some(OnboardingStep::TmdbKey),
                        initial_providers: None,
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
