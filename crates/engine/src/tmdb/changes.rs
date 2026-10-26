use crate::tmdb::client::{TmdbClient, DEFAULT_TIMEOUT_SECS, DEFAULT_TMDB_BASE_URL};
use crate::traits::{ConfigStore, TmdbChangesProvider};
use async_trait::async_trait;
use shared::models::EngineError;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

/// TMDB 24h changes delta client querying `/3/tv/changes` to discover modified show IDs.
#[derive(Clone)]
pub struct TmdbChangesClient {
    client: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    config_store: Option<Arc<dyn ConfigStore>>,
    rate_limit_delay: Duration,
}

impl std::fmt::Debug for TmdbChangesClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TmdbChangesClient")
            .field("base_url", &self.base_url)
            .field("has_api_key", &self.api_key.is_some())
            .field("has_config_store", &self.config_store.is_some())
            .field("rate_limit_delay", &self.rate_limit_delay)
            .finish()
    }
}

impl Default for TmdbChangesClient {
    fn default() -> Self {
        Self::new()
    }
}

impl From<TmdbClient> for TmdbChangesClient {
    fn from(tmdb_client: TmdbClient) -> Self {
        Self::from_tmdb_client(&tmdb_client)
    }
}

impl TmdbChangesClient {
    /// Creates a new `TmdbChangesClient` with default base URL and timeout.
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
            rate_limit_delay: Duration::ZERO,
        }
    }

    /// Creates a `TmdbChangesClient` sharing configuration from a `TmdbClient`.
    pub fn from_tmdb_client(tmdb_client: &TmdbClient) -> Self {
        Self {
            client: tmdb_client.client.clone(),
            base_url: tmdb_client.base_url.clone(),
            api_key: tmdb_client.api_key.clone(),
            config_store: tmdb_client.config_store.clone(),
            rate_limit_delay: Duration::ZERO,
        }
    }

    /// Sets a custom base URL for the TMDB API.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Returns the configured base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Sets a custom `reqwest::Client`.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Sets a custom request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        self
    }

    /// Sets an explicit TMDB API key.
    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// Sets a configuration store for dynamically resolving the TMDB API key.
    pub fn with_config_store(mut self, config_store: Arc<dyn ConfigStore>) -> Self {
        self.config_store = Some(config_store);
        self
    }

    /// Sets the rate limit delay between paginated requests.
    pub fn with_rate_limit_delay(mut self, delay: Duration) -> Self {
        self.rate_limit_delay = delay;
        self
    }

    /// Returns the configured rate limit delay between paginated requests.
    pub fn rate_limit_delay(&self) -> Duration {
        self.rate_limit_delay
    }

    /// Resolves the TMDB API key from direct configuration or the backing `ConfigStore`.
    pub async fn resolve_api_key(&self) -> Option<String> {
        if let Some(key) = self.api_key.as_deref().filter(|k| !k.trim().is_empty()) {
            return Some(key.trim().to_string());
        }
        if let Some(ref store) = self.config_store {
            let key = store.get_tmdb_api_key().await.ok().flatten()?;
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        None
    }

    fn endpoint_url(&self) -> String {
        let trimmed = self.base_url.trim_end_matches('/');
        if trimmed.ends_with("/3") {
            format!("{trimmed}/tv/changes")
        } else {
            format!("{trimmed}/3/tv/changes")
        }
    }

    /// Queries `/3/tv/changes` with `start_date` and `end_date` parameters across all pages
    /// and returns unique modified series IDs.
    pub async fn fetch_changed_show_ids(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<String>, EngineError> {
        let start = start_date.trim();
        let end = end_date.trim();
        if start.is_empty() || end.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "start_date and end_date must not be empty".to_string(),
            ));
        }

        let api_key_opt = self.resolve_api_key().await;
        let url = self.endpoint_url();

        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        let mut page: u32 = 1;

        loop {
            if page > 1 && !self.rate_limit_delay.is_zero() {
                tokio::time::sleep(self.rate_limit_delay).await;
            }
            let page_str = page.to_string();
            let mut req = self
                .client
                .get(&url)
                .header(reqwest::header::ACCEPT, "application/json")
                .query(&[
                    ("start_date", start),
                    ("end_date", end),
                    ("page", page_str.as_str()),
                ]);

            if let Some(ref key) = api_key_opt {
                if key.starts_with("eyJ") {
                    req = req.header(reqwest::header::AUTHORIZATION, format!("Bearer {key}"));
                } else {
                    req = req.query(&[("api_key", key.as_str())]);
                }
            }

            let resp = req.send().await.map_err(|err| {
                let sanitized = sanitize_key(&err.to_string(), api_key_opt.as_deref());
                EngineError::ConnectionFailed(format!("TMDB network request failed: {sanitized}"))
            })?;

            let status = resp.status();
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                return Err(EngineError::ConnectionFailed(
                    "TMDB request rate limited (HTTP 429)".to_string(),
                ));
            }
            if status == reqwest::StatusCode::UNAUTHORIZED
                || status == reqwest::StatusCode::FORBIDDEN
            {
                return Err(EngineError::ConnectionFailed(format!(
                    "TMDB request unauthorized (HTTP {})",
                    status.as_u16()
                )));
            }
            if !status.is_success() {
                return Err(EngineError::ConnectionFailed(format!(
                    "TMDB changes request failed with status HTTP {status}"
                )));
            }

            let json: serde_json::Value = resp.json().await.map_err(|err| {
                let sanitized = sanitize_key(&err.to_string(), api_key_opt.as_deref());
                EngineError::ConnectionFailed(format!(
                    "Failed to parse TMDB changes JSON: {sanitized}"
                ))
            })?;

            let page_items = extract_ids_from_page(&json, &mut seen, &mut ids);
            let total_pages = json
                .get("total_pages")
                .and_then(|v| v.as_u64())
                .unwrap_or(1) as u32;

            if page >= total_pages || page_items == 0 {
                break;
            }
            page += 1;
        }

        Ok(ids)
    }
}

fn sanitize_key(text: &str, key: Option<&str>) -> String {
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(secret) => text.replace(secret, "[REDACTED]"),
        None => text.to_string(),
    }
}

fn extract_ids_from_page(
    json: &serde_json::Value,
    seen: &mut HashSet<String>,
    ids: &mut Vec<String>,
) -> usize {
    let Some(results) = json.get("results").and_then(|v| v.as_array()) else {
        return 0;
    };

    let mut page_items = 0;
    for item in results {
        let maybe_id = item.get("id").and_then(|v| match v {
            serde_json::Value::Number(num) => Some(num.to_string()),
            serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        });
        if let Some(id) = maybe_id {
            page_items += 1;
            if seen.insert(id.clone()) {
                ids.push(id);
            }
        }
    }
    page_items
}

#[async_trait]
impl TmdbChangesProvider for TmdbChangesClient {
    async fn fetch_changed_show_ids(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<String>, EngineError> {
        TmdbChangesClient::fetch_changed_show_ids(self, start_date, end_date).await
    }
}

impl TmdbClient {
    /// Creates a `TmdbChangesClient` bound to this `TmdbClient`.
    pub fn changes_client(&self) -> TmdbChangesClient {
        TmdbChangesClient::from_tmdb_client(self)
    }

    /// Queries `/3/tv/changes` with `start_date` and `end_date` parameters across all pages.
    pub async fn fetch_changed_show_ids(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<String>, EngineError> {
        self.changes_client()
            .fetch_changed_show_ids(start_date, end_date)
            .await
    }
}

#[async_trait]
impl TmdbChangesProvider for TmdbClient {
    async fn fetch_changed_show_ids(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<String>, EngineError> {
        TmdbClient::fetch_changed_show_ids(self, start_date, end_date).await
    }
}
