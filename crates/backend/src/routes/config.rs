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

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct EpgConfigPayload {
    pub xmltv_epg_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_urls: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programme_count: Option<u64>,
}

/// Handler for `GET /api/v1/config/epg`.
pub async fn get_epg_config_handler(State(config_state): State<ConfigState>) -> impl IntoResponse {
    let (last_synced_at, programme_count) = match &config_state.epg_store {
        Some(store) => match store.get_epg_sync_metadata().await {
            Ok(Some(meta)) => (Some(meta.last_synced_at), Some(meta.programme_count)),
            _ => (None, Some(0)),
        },
        None => (None, None),
    };

    match config_state.config_store.get_xmltv_epg_url().await {
        Ok(xmltv_epg_url) => (
            StatusCode::OK,
            Json(EpgConfigPayload {
                xmltv_epg_url,
                default_url: Some(engine::DEFAULT_UK_XMLTV_EPG_URL.to_string()),
                default_urls: Some(engine::epg::default_uk_epg_urls()),
                last_synced_at,
                programme_count,
            }),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Failed to read EPG configuration: {error}")
            })),
        )
            .into_response(),
    }
}

/// Handler for `POST /api/v1/config/epg`.
pub async fn set_epg_config_handler(
    State(config_state): State<ConfigState>,
    Json(payload): Json<EpgConfigPayload>,
) -> impl IntoResponse {
    let cleaned = payload
        .xmltv_epg_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match config_state.config_store.set_xmltv_epg_url(cleaned).await {
        Ok(()) => (
            StatusCode::OK,
            Json(EpgConfigPayload {
                xmltv_epg_url: cleaned.map(str::to_string),
                default_url: None,
                default_urls: None,
                last_synced_at: None,
                programme_count: None,
            }),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Failed to persist EPG configuration: {error}")
            })),
        )
            .into_response(),
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct StreamingAvailabilityConfigResponse {
    pub is_configured: bool,
    pub use_rapidapi: bool,
    pub last_synced_at: Option<String>,
    pub item_count: u64,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Default)]
pub struct StreamingAvailabilityConfigUpdateRequest {
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_key: Option<bool>,
    #[serde(default)]
    pub use_rapidapi: Option<bool>,
}

/// Handler for `GET /api/v1/config/streaming-availability`.
/// Never returns the raw API key in the response body.
pub async fn get_streaming_availability_config_handler(
    State(config_state): State<ConfigState>,
) -> impl IntoResponse {
    let is_configured = match config_state
        .config_store
        .get_streaming_availability_api_key()
        .await
    {
        Ok(k) => k.is_some_and(|s| !s.trim().is_empty()),
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Failed to read Streaming Availability configuration: {error}")
                })),
            )
                .into_response();
        }
    };

    let use_rapidapi = config_state
        .config_store
        .get_streaming_availability_use_rapidapi()
        .await
        .unwrap_or(false);

    let (last_synced_at, item_count) = match &config_state.streaming_availability_store {
        Some(store) => match store.get_streaming_availability_sync_metadata().await {
            Ok(Some(meta)) => (Some(meta.last_synced_at), meta.item_count),
            _ => (None, 0),
        },
        None => (None, 0),
    };

    (
        StatusCode::OK,
        Json(StreamingAvailabilityConfigResponse {
            is_configured,
            use_rapidapi,
            last_synced_at,
            item_count,
        }),
    )
        .into_response()
}

/// Handler for `POST /api/v1/config/streaming-availability`.
pub async fn set_streaming_availability_config_handler(
    State(config_state): State<ConfigState>,
    Json(payload): Json<StreamingAvailabilityConfigUpdateRequest>,
) -> impl IntoResponse {
    if let Some(use_rapidapi) = payload.use_rapidapi {
        if let Err(error) = config_state
            .config_store
            .set_streaming_availability_use_rapidapi(use_rapidapi)
            .await
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Failed to persist Streaming Availability mode: {error}")
                })),
            )
                .into_response();
        }
    }

    if payload.clear_key == Some(true) {
        if let Err(error) = config_state
            .config_store
            .set_streaming_availability_api_key(None)
            .await
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Failed to clear Streaming Availability API key: {error}")
                })),
            )
                .into_response();
        }
        if let Some(ref store) = config_state.streaming_availability_store {
            let _ = store.clear_streaming_upcoming_drops().await;
        }
    } else if let Some(ref raw_key) = payload.api_key {
        let trimmed = raw_key.trim();
        let next_key = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
        if let Err(error) = config_state
            .config_store
            .set_streaming_availability_api_key(next_key)
            .await
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Failed to persist Streaming Availability API key: {error}")
                })),
            )
                .into_response();
        }
        if next_key.is_none() {
            if let Some(ref store) = config_state.streaming_availability_store {
                let _ = store.clear_streaming_upcoming_drops().await;
            }
        }
    }

    get_streaming_availability_config_handler(State(config_state))
        .await
        .into_response()
}
