use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{ConfigResponse, TmdbKeyRequest};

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
    let key_success =
        execute_key_submission(raw_key, is_submitting, error_message, None, api_post_key).await;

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
