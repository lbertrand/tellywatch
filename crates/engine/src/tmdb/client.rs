use crate::traits::{ConfigStore, TmdbValidator};
use async_trait::async_trait;
use shared::models::ValidatorError;
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_TMDB_BASE_URL: &str = "https://api.themoviedb.org";
pub const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Production TMDB API client implementing `TmdbValidator`.
#[derive(Clone)]
pub struct TmdbClient {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) api_key: Option<String>,
    pub(crate) config_store: Option<Arc<dyn ConfigStore>>,
}

impl std::fmt::Debug for TmdbClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TmdbClient")
            .field("base_url", &self.base_url)
            .field("has_api_key", &self.api_key.is_some())
            .field("has_config_store", &self.config_store.is_some())
            .finish()
    }
}

impl Default for TmdbClient {
    fn default() -> Self {
        Self::new()
    }
}

impl TmdbClient {
    /// Creates a new `TmdbClient` with default base URL and timeout.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TMDB_BASE_URL.to_string(),
            api_key: None,
            config_store: None,
        }
    }

    /// Sets an optional dynamic config store to resolve TMDB API key.
    pub fn with_config_store(mut self, config_store: Arc<dyn ConfigStore>) -> Self {
        self.config_store = Some(config_store);
        self
    }

    /// Dynamically resolves the API key from explicit setting or ConfigStore.
    pub async fn resolve_api_key(&self) -> Option<String> {
        let inline = self
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty());
        if let Some(k) = inline {
            return Some(k.to_string());
        }
        let key = self
            .config_store
            .as_ref()?
            .get_tmdb_api_key()
            .await
            .ok()??;
        (!key.trim().is_empty()).then(|| key.trim().to_string())
    }

    /// Sets a custom base URL for the TMDB API (useful for testing).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets an optional TMDB API key on the client.
    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// Returns the configured API key, if set.
    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    /// Sets a custom request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        self
    }

    /// Sets a custom reqwest client.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Returns the configured base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }
}

#[async_trait]
impl TmdbValidator for TmdbClient {
    async fn validate_key(&self, key: &str) -> Result<bool, ValidatorError> {
        let trimmed_key = key.trim();
        if trimmed_key.is_empty() {
            return Ok(false);
        }

        let url = format!("{}/3/authentication", self.base_url.trim_end_matches('/'));

        let mut request = self
            .client
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/json");

        if trimmed_key.starts_with("eyJ") {
            request = request.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {trimmed_key}"),
            );
        } else {
            request = request.query(&[("api_key", trimmed_key)]);
        }

        let response = match request.send().await {
            Ok(http_response) => http_response,
            Err(error) => {
                if error.is_timeout() {
                    return Err(ValidatorError::Timeout);
                }
                let raw_error = error.to_string();
                let sanitized = sanitize_key(&raw_error, trimmed_key);
                return Err(ValidatorError::Network(sanitized));
            }
        };

        let status = response.status();
        if status.is_success() {
            if let Ok(body) = response.text().await {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                    if let Some(success) = json.get("success").and_then(|v| v.as_bool()) {
                        return Ok(success);
                    }
                }
            }
            Ok(true)
        } else if status == reqwest::StatusCode::UNAUTHORIZED
            || status == reqwest::StatusCode::NOT_FOUND
            || status == reqwest::StatusCode::FORBIDDEN
        {
            Ok(false)
        } else {
            let raw_body = response.text().await.unwrap_or_default();
            let sanitized = sanitize_key(&raw_body, trimmed_key);
            Err(ValidatorError::Api {
                status: status.as_u16(),
                message: if sanitized.trim().is_empty() {
                    status.canonical_reason().unwrap_or("API error").to_string()
                } else {
                    sanitized
                },
            })
        }
    }
}

fn sanitize_key(text: &str, key: &str) -> String {
    let key_trimmed = key.trim();
    if key_trimmed.is_empty() {
        text.to_string()
    } else {
        text.replace(key_trimmed, "[REDACTED]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use tokio::net::TcpListener;

    async fn spawn_test_server(app: Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("Failed to bind ephemeral test server port");
        let addr = listener.local_addr().expect("Failed to get local address");
        tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("Test server failed");
        });
        format!("http://{}", addr)
    }

    mod when_validating_tmdb_api_key {
        use super::*;

        #[tokio::test]
        async fn returns_true_on_200_ok() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async {
                    (
                        StatusCode::OK,
                        r#"{"success":true,"status_code":1,"status_message":"Success."}"#,
                    )
                        .into_response()
                }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("valid_api_key").await;
            assert_eq!(result, Ok(true));
        }

        #[tokio::test]
        async fn returns_false_on_401_unauthorized() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async {
                    (
                        StatusCode::UNAUTHORIZED,
                        r#"{"status_code":7,"status_message":"Invalid API key: You must be granted a valid key."}"#,
                    )
                        .into_response()
                }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("invalid_key").await;
            assert_eq!(result, Ok(false));
        }

        #[tokio::test]
        async fn returns_false_on_404_or_403() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async { (StatusCode::NOT_FOUND, "Not Found").into_response() }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("key_404").await;
            assert_eq!(result, Ok(false));
        }

        #[tokio::test]
        async fn returns_timeout_error_on_network_timeout() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    (StatusCode::OK, r#"{"success":true}"#).into_response()
                }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new()
                .with_base_url(base_url)
                .with_timeout(Duration::from_millis(50));

            let result = client.validate_key("timeout_key").await;
            assert_eq!(result, Err(ValidatorError::Timeout));
        }

        #[tokio::test]
        async fn returns_network_error_without_leaking_key() {
            let client = TmdbClient::new()
                .with_base_url("http://127.0.0.1:1") // Unreachable port
                .with_timeout(Duration::from_millis(500));

            let secret_key = "super_secret_tmdb_key_987654321";
            let result = client.validate_key(secret_key).await;

            match result {
                Err(ValidatorError::Network(err_msg)) => {
                    assert!(
                        !err_msg.contains(secret_key),
                        "Network error must not contain secret key, got: {err_msg}"
                    );
                }
                other => panic!("Expected ValidatorError::Network, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn returns_api_error_on_500_server_error_without_leaking_key() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async {
                    (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response()
                }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let secret_key = "super_secret_500_key";
            let result = client.validate_key(secret_key).await;
            match result {
                Err(ValidatorError::Api { status, message }) => {
                    assert_eq!(status, 500);
                    assert!(
                        !message.contains(secret_key),
                        "Api error must not contain secret key, got: {message}"
                    );
                }
                other => panic!("Expected ValidatorError::Api, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn returns_false_on_empty_or_whitespace_key() {
            let client = TmdbClient::new();
            assert_eq!(client.validate_key("").await, Ok(false));
            assert_eq!(client.validate_key("   \t\n").await, Ok(false));
        }

        #[tokio::test]
        async fn returns_true_on_jwt_bearer_token_and_sends_authorization_header() {
            use axum::http::HeaderMap;

            let app = Router::new().route(
                "/3/authentication",
                get(|headers: HeaderMap| async move {
                    let auth = headers.get("authorization").and_then(|v| v.to_str().ok());
                    if auth == Some("Bearer eyJhbGciOiJIUzI1NiJ9.test_token") {
                        (StatusCode::OK, r#"{"success":true}"#).into_response()
                    } else {
                        (StatusCode::UNAUTHORIZED, r#"{"success":false}"#).into_response()
                    }
                }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("eyJhbGciOiJIUzI1NiJ9.test_token").await;
            assert_eq!(result, Ok(true));
        }

        #[tokio::test]
        async fn returns_false_when_200_json_contains_success_false() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async { (StatusCode::OK, r#"{"success":false}"#).into_response() }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("some_key").await;
            assert_eq!(result, Ok(false));
        }

        #[tokio::test]
        async fn returns_canonical_status_when_error_body_is_empty() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async { (StatusCode::BAD_GATEWAY, "").into_response() }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("test_key").await;
            match result {
                Err(ValidatorError::Api { status, message }) => {
                    assert_eq!(status, 502);
                    assert_eq!(message, "Bad Gateway");
                }
                other => panic!("Expected ValidatorError::Api, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn client_construction_with_client_and_getters() {
            let reqwest_client = reqwest::Client::builder().build().unwrap();
            let client = TmdbClient::new()
                .with_base_url("https://custom.tmdb.org")
                .with_client(reqwest_client)
                .with_timeout(Duration::from_secs(5));
            assert_eq!(client.base_url(), "https://custom.tmdb.org");

            let default_client = TmdbClient::default();
            assert_eq!(default_client.base_url(), DEFAULT_TMDB_BASE_URL);
        }

        #[tokio::test]
        async fn returns_api_error_on_429_rate_limit() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async {
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        r#"{"status_message":"Rate limit exceeded"}"#,
                    )
                        .into_response()
                }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("rate_limit_key").await;
            match result {
                Err(ValidatorError::Api { status, message }) => {
                    assert_eq!(status, 429);
                    assert!(message.contains("Rate limit exceeded"));
                }
                other => panic!("Expected ValidatorError::Api, got {other:?}"),
            }
        }

        #[tokio::test]
        async fn returns_true_on_200_ok_with_plain_text() {
            let app = Router::new().route(
                "/3/authentication",
                get(|| async { (StatusCode::OK, "plain-text-content").into_response() }),
            );
            let base_url = spawn_test_server(app).await;
            let client = TmdbClient::new().with_base_url(base_url);

            let result = client.validate_key("plain_text_key").await;
            assert_eq!(result, Ok(true));
        }

        #[tokio::test]
        async fn dynamically_resolves_api_key_from_config_store() {
            let config_store = std::sync::Arc::new(crate::config::MockConfigStore::with_key(
                "dynamic_secret_key",
            ));
            let client = TmdbClient::new().with_config_store(config_store);
            assert_eq!(
                client.resolve_api_key().await,
                Some("dynamic_secret_key".to_string())
            );
        }
    }
}
