use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use shared::models::{ConfigResponse, TmdbKeyRequest, ValidatorError};

pub use crate::state::ConfigState;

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
            Ok(()) => (
                StatusCode::OK,
                Json(ConfigResponse {
                    is_configured: true,
                }),
            )
                .into_response(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{header, Request, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use engine::{MockConfigStore, MockTmdbValidator, TmdbValidator};
    use http_body_util::BodyExt;
    use std::sync::Arc;
    use tower::ServiceExt;

    fn setup_test_app(
        config_store: Arc<MockConfigStore>,
        tmdb_validator: Arc<MockTmdbValidator>,
    ) -> Router {
        let config_state = ConfigState {
            config_store,
            tmdb_validator,
        };

        Router::new()
            .route(
                "/api/v1/config",
                get(get_config_handler).post(set_config_handler),
            )
            .with_state(config_state)
    }

    mod when_getting_config {
        use super::*;

        #[tokio::test]
        async fn returns_200_ok_and_is_configured_false_when_store_is_empty() {
            let store = Arc::new(MockConfigStore::new());
            let validator = Arc::new(MockTmdbValidator::new(true));
            let app = setup_test_app(store, validator);

            let request = Request::builder()
                .uri("/api/v1/config")
                .body(axum::body::Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let config: ConfigResponse = serde_json::from_slice(&body_bytes).unwrap();
            assert!(!config.is_configured);
        }

        #[tokio::test]
        async fn returns_200_ok_and_is_configured_true_when_key_is_stored() {
            let store = Arc::new(MockConfigStore::with_key("tmdb_valid_key_123"));
            let validator = Arc::new(MockTmdbValidator::new(true));
            let app = setup_test_app(store, validator);

            let request = Request::builder()
                .uri("/api/v1/config")
                .body(axum::body::Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let config: ConfigResponse = serde_json::from_slice(&body_bytes).unwrap();
            assert!(config.is_configured);
        }

        #[tokio::test]
        async fn returns_500_internal_server_error_when_config_store_fails() {
            let store = Arc::new(MockConfigStore::new().with_get_failure(true));
            let validator = Arc::new(MockTmdbValidator::new(true));
            let app = setup_test_app(store, validator);

            let request = Request::builder()
                .uri("/api/v1/config")
                .body(axum::body::Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }

    mod when_setting_config {
        use super::*;
        use engine::traits::ConfigStore;

        #[tokio::test]
        async fn returns_200_ok_and_persists_valid_key() {
            let store = Arc::new(MockConfigStore::new());
            let validator = Arc::new(MockTmdbValidator::new(true));
            let app = setup_test_app(store.clone(), validator);

            let payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: "tmdb_secret_key_999".to_string(),
            })
            .unwrap();

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(payload))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let config: ConfigResponse = serde_json::from_slice(&body_bytes).unwrap();
            assert!(config.is_configured);

            let stored_key = store.get_tmdb_api_key().await.unwrap();
            assert_eq!(stored_key, Some("tmdb_secret_key_999".to_string()));
        }

        #[tokio::test]
        async fn returns_400_bad_request_and_does_not_persist_when_key_is_invalid() {
            let store = Arc::new(MockConfigStore::new());
            let validator = Arc::new(MockTmdbValidator::new(false));
            let app = setup_test_app(store.clone(), validator);

            let payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: "invalid_key_xyz".to_string(),
            })
            .unwrap();

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(payload))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);

            let stored_key = store.get_tmdb_api_key().await.unwrap();
            assert_eq!(stored_key, None);
        }

        #[tokio::test]
        async fn returns_400_bad_request_on_empty_or_whitespace_key() {
            let store = Arc::new(MockConfigStore::new());
            let validator = Arc::new(MockTmdbValidator::new(true));
            let app = setup_test_app(store.clone(), validator);

            let payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: "   \t  ".to_string(),
            })
            .unwrap();

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(payload))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);

            let stored_key = store.get_tmdb_api_key().await.unwrap();
            assert_eq!(stored_key, None);
        }

        #[tokio::test]
        async fn returns_504_gateway_timeout_when_validator_times_out() {
            let store = Arc::new(MockConfigStore::new());
            let validator = Arc::new(MockTmdbValidator::new(true).with_timeout());
            let app = setup_test_app(store.clone(), validator);

            let payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: "timeout_key".to_string(),
            })
            .unwrap();

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(payload))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);

            let stored_key = store.get_tmdb_api_key().await.unwrap();
            assert_eq!(stored_key, None);
        }

        #[tokio::test]
        async fn returns_502_bad_gateway_when_validator_reports_network_error_without_key_leak() {
            let store = Arc::new(MockConfigStore::new());
            let validator =
                Arc::new(MockTmdbValidator::new(true).with_network_error("connection refused"));
            let app = setup_test_app(store.clone(), validator);

            let secret_key = "super_secret_key_12345";
            let payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: secret_key.to_string(),
            })
            .unwrap();

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(payload))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::BAD_GATEWAY);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let body_str = String::from_utf8_lossy(&body_bytes);
            assert!(
                !body_str.contains(secret_key),
                "Error response body must not leak secret API key"
            );

            let stored_key = store.get_tmdb_api_key().await.unwrap();
            assert_eq!(stored_key, None);
        }

        #[tokio::test]
        async fn returns_502_bad_gateway_when_validator_reports_api_error_without_key_leak() {
            let store = Arc::new(MockConfigStore::new());
            let validator =
                Arc::new(MockTmdbValidator::new(true).with_api_error(503, "Service Unavailable"));
            let app = setup_test_app(store.clone(), validator);

            let secret_key = "secret_key_api_fail";
            let payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: secret_key.to_string(),
            })
            .unwrap();

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(payload))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::BAD_GATEWAY);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let body_str = String::from_utf8_lossy(&body_bytes);
            assert!(
                !body_str.contains(secret_key),
                "Error response body must not leak secret API key"
            );

            let stored_key = store.get_tmdb_api_key().await.unwrap();
            assert_eq!(stored_key, None);
        }

        #[tokio::test]
        async fn returns_500_internal_server_error_when_config_store_set_fails() {
            let store = Arc::new(MockConfigStore::new().with_set_failure(true));
            let validator = Arc::new(MockTmdbValidator::new(true));
            let app = setup_test_app(store.clone(), validator);

            let payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: "valid_key".to_string(),
            })
            .unwrap();

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(payload))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }

        #[tokio::test]
        async fn full_bdd_roundtrip_valid_post_then_get_returns_is_configured_true() {
            let store = Arc::new(MockConfigStore::new());
            let validator = Arc::new(MockTmdbValidator::new(true));
            let config_state = ConfigState {
                config_store: store,
                tmdb_validator: validator,
            };

            let app = Router::new()
                .route(
                    "/api/v1/config",
                    get(get_config_handler).post(set_config_handler),
                )
                .with_state(config_state);

            // Step 1: Initial GET returns is_configured: false
            let initial_get_request = Request::builder()
                .uri("/api/v1/config")
                .body(axum::body::Body::empty())
                .unwrap();
            let initial_response = app.clone().oneshot(initial_get_request).await.unwrap();
            assert_eq!(initial_response.status(), StatusCode::OK);
            let initial_response_body = initial_response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes();
            let initial_config: ConfigResponse =
                serde_json::from_slice(&initial_response_body).unwrap();
            assert!(!initial_config.is_configured);

            // Step 2: POST valid key returns 200 OK and is_configured: true
            let post_payload = serde_json::to_string(&TmdbKeyRequest {
                api_key: "tmdb_roundtrip_valid_key".to_string(),
            })
            .unwrap();
            let post_request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(post_payload))
                .unwrap();
            let post_response = app.clone().oneshot(post_request).await.unwrap();
            assert_eq!(post_response.status(), StatusCode::OK);
            let post_response_body = post_response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes();
            let post_config: ConfigResponse = serde_json::from_slice(&post_response_body).unwrap();
            assert!(post_config.is_configured);

            // Step 3: Subsequent GET returns is_configured: true
            let subsequent_get_request = Request::builder()
                .uri("/api/v1/config")
                .body(axum::body::Body::empty())
                .unwrap();
            let subsequent_response = app.oneshot(subsequent_get_request).await.unwrap();
            assert_eq!(subsequent_response.status(), StatusCode::OK);
            let subsequent_response_body = subsequent_response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes();
            let subsequent_config: ConfigResponse =
                serde_json::from_slice(&subsequent_response_body).unwrap();
            assert!(subsequent_config.is_configured);
        }

        #[tokio::test]
        async fn returns_500_internal_server_error_when_validator_reports_serialization_error() {
            struct FailingValidator;

            #[async_trait::async_trait]
            impl TmdbValidator for FailingValidator {
                async fn validate_key(&self, _api_key: &str) -> Result<bool, ValidatorError> {
                    Err(ValidatorError::Serialization(
                        "Corrupted response payload".to_string(),
                    ))
                }
            }

            let config_state = ConfigState {
                config_store: Arc::new(MockConfigStore::new()),
                tmdb_validator: Arc::new(FailingValidator),
            };

            let app = Router::new()
                .route(
                    "/api/v1/config",
                    get(get_config_handler).post(set_config_handler),
                )
                .with_state(config_state);

            let request = Request::builder()
                .method("POST")
                .uri("/api/v1/config")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(
                    serde_json::to_string(&TmdbKeyRequest {
                        api_key: "valid_key_123".into(),
                    })
                    .unwrap(),
                ))
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}
