use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use shared::models::{ConfigResponse, TmdbKeyRequest, ValidatorError};

pub use crate::state::ConfigState;
use crate::worker::sync_tmdb_providers;

/// Handler for `GET /api/v1/config`.
///
/// Returns a `ConfigResponse` indicating whether a TMDB API key is currently configured.
pub async fn get_config_handler(State(config_state): State<ConfigState>) -> impl IntoResponse {
    match config_state.config_store.get_tmdb_api_key().await {
        Ok(maybe_key) => {
            let is_configured = maybe_key.map(|k| !k.trim().is_empty()).unwrap_or(false);
            (StatusCode::OK, Json(ConfigResponse { is_configured })).into_response()
        }
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Failed to read configuration: {error}")
            })),
        )
            .into_response(),
    }
}

/// Handler for `POST /api/v1/config`.
///
/// Validates the provided TMDB API key using `TmdbValidator`.
/// If valid, persists the key via `ConfigStore` and returns 200 OK with `is_configured: true`.
/// If invalid or empty, returns 400 Bad Request without persisting.
/// If validation encounters network or timeout failures, returns appropriate 5xx status codes.
pub async fn set_config_handler(
    State(config_state): State<ConfigState>,
    Json(payload): Json<TmdbKeyRequest>,
) -> impl IntoResponse {
    let key = payload.api_key.trim();
    if key.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Invalid TMDB API key, please verify"
            })),
        )
            .into_response();
    }

    match config_state.tmdb_validator.validate_key(key).await {
        Ok(true) => match config_state.config_store.set_tmdb_api_key(key).await {
            Ok(()) => {
                // The key is already persisted; a sync failure is recovered by the startup refresh.
                if let Err(error) = sync_tmdb_providers(
                    &*config_state.config_store,
                    &*config_state.tmdb_provider,
                    &*config_state.subscription_store,
                    key,
                )
                .await
                {
                    tracing::warn!("TMDB provider sync after key save failed: {error}");
                }
                (
                    StatusCode::OK,
                    Json(ConfigResponse {
                        is_configured: true,
                    }),
                )
                    .into_response()
            }
            Err(error) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Failed to persist configuration: {error}")
                })),
            )
                .into_response(),
        },
        Ok(false) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Invalid TMDB API key, please verify"
            })),
        )
            .into_response(),
        Err(ValidatorError::Timeout) => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(serde_json::json!({
                "error": "TMDB validation timed out"
            })),
        )
            .into_response(),
        Err(ValidatorError::Network(error_message)) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "error": format!("Network error during TMDB validation: {error_message}")
            })),
        )
            .into_response(),
        Err(ValidatorError::Api { status, message }) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "error": format!("TMDB API error ({status}): {message}")
            })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Validation failed: {error}")
            })),
        )
            .into_response(),
    }
}
