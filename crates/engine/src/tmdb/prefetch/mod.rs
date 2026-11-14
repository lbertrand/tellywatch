use async_trait::async_trait;
use shared::models::{EngineError, PrefetchOutcome, ShowSearchResult};
use std::sync::Arc;
use std::time::Duration;

use crate::traits::{CatalogEnricher, CatalogStore, ConfigStore, ImageCacheStore};

pub mod batch;
pub mod query;

pub const DEFAULT_TMDB_API_BASE_URL: &str = "https://api.themoviedb.org/3";
pub const DEFAULT_TMDB_IMAGE_BASE_URL: &str = "https://image.tmdb.org/t/p/w500";
pub const DEFAULT_RATE_LIMIT_DELAY_MS: u64 = 250;
pub const DEFAULT_PREFETCH_CONCURRENCY: usize = 1;

/// TMDB prefetch worker downloading metadata and poster images for unhydrated shows.
#[derive(Clone)]
pub struct TmdbPrefetcher {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) image_base_url: String,
    pub(crate) api_key: Option<String>,
    pub(crate) config_store: Option<Arc<dyn ConfigStore>>,
    pub(crate) rate_limit_delay: Duration,
    pub(crate) concurrency: usize,
    pub(crate) download_images: bool,
    pub(crate) in_flight: Arc<tokio::sync::Mutex<std::collections::HashSet<String>>>,
}

impl Default for TmdbPrefetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl TmdbPrefetcher {
    /// Creates a new `TmdbPrefetcher` with standard default endpoints and rate limiting.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TMDB_API_BASE_URL.to_string(),
            image_base_url: DEFAULT_TMDB_IMAGE_BASE_URL.to_string(),
            api_key: None,
            config_store: None,
            rate_limit_delay: Duration::from_millis(DEFAULT_RATE_LIMIT_DELAY_MS),
            concurrency: DEFAULT_PREFETCH_CONCURRENCY,
            download_images: true,
            in_flight: Arc::new(tokio::sync::Mutex::new(std::collections::HashSet::new())),
        }
    }

    /// Customizes the HTTP client.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Sets the TMDB API base URL.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets the TMDB CDN image base URL.
    pub fn with_image_base_url(mut self, image_base_url: impl Into<String>) -> Self {
        self.image_base_url = image_base_url.into();
        self
    }

    /// Sets an optional TMDB API key.
    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// Sets an optional configuration store for dynamically resolving the TMDB API key.
    pub fn with_config_store(mut self, config_store: Arc<dyn ConfigStore>) -> Self {
        self.config_store = Some(config_store);
        self
    }

    /// Configures the rate limit delay between external HTTP requests (default 250ms).
    pub fn with_rate_limit_delay(mut self, delay: Duration) -> Self {
        self.rate_limit_delay = delay;
        self
    }

    /// Returns the configured rate limit delay.
    pub fn rate_limit_delay(&self) -> Duration {
        self.rate_limit_delay
    }

    /// Configures the maximum concurrency level for parallel prefetching (default 1).
    pub fn with_concurrency(mut self, concurrency: usize) -> Self {
        self.concurrency = concurrency.max(1);
        self
    }

    /// Returns the configured concurrency level.
    pub fn concurrency(&self) -> usize {
        self.concurrency
    }

    /// Controls whether prefetch operations download poster images immediately.
    pub fn with_download_images(mut self, download: bool) -> Self {
        self.download_images = download;
        self
    }

    /// Returns whether image downloading is enabled in the combined prefetcher.
    pub fn download_images(&self) -> bool {
        self.download_images
    }

    /// Resolves the TMDB API key from direct configuration or the backing config store.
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

    /// Shared DRY helper method to fetch show details with external IDs from TMDB.
    /// Appends `append_to_response=external_ids` to `/3/tv/{id}`.
    /// Extracts `external_ids.imdb_id` and `external_ids.tvdb_id`.
    /// Replaces `'none'` or missing poster with `None` (storing NULL in database).
    pub async fn fetch_tmdb_show(
        client: &reqwest::Client,
        base_url: &str,
        api_key: Option<&str>,
        show_id: &str,
    ) -> FetchTmdbOutcome {
        let base = base_url.trim_end_matches('/');
        let mut api_url =
            format!("{base}/tv/{show_id}?append_to_response=external_ids,translations");
        if let Some(key) = api_key {
            api_url.push_str(&format!("&api_key={key}"));
        }

        let resp = match client.get(&api_url).send().await {
            Ok(r) => r,
            Err(e) => {
                if e.is_timeout() || e.is_connect() {
                    return FetchTmdbOutcome::Throttled;
                }
                return FetchTmdbOutcome::Failed(e.to_string());
            }
        };

        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
            || resp.status().is_server_error()
        {
            return FetchTmdbOutcome::Throttled;
        }

        if resp.status() == reqwest::StatusCode::NOT_FOUND || resp.status().is_client_error() {
            return FetchTmdbOutcome::NotFound;
        }

        if !resp.status().is_success() {
            return FetchTmdbOutcome::Failed(format!("HTTP {}", resp.status()));
        }

        let json: serde_json::Value = match resp.json().await {
            Ok(j) => j,
            Err(e) => return FetchTmdbOutcome::Failed(e.to_string()),
        };

        let mut title = json
            .get("name")
            .or_else(|| json.get("title"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let original_title = json
            .get("original_name")
            .or_else(|| json.get("original_title"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if title == original_title {
            if let Some(translations) = json
                .get("translations")
                .and_then(|t| t.get("translations"))
                .and_then(|v| v.as_array())
            {
                for trans in translations {
                    if trans.get("iso_639_1").and_then(|v| v.as_str()) == Some("en") {
                        if let Some(en_name) = trans
                            .get("data")
                            .and_then(|d| d.get("name"))
                            .and_then(|n| n.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                        {
                            title = Some(en_name);
                            break;
                        }
                    }
                }
            }
        }

        let overview = json
            .get("overview")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let release_year = json
            .get("first_air_date")
            .and_then(|v| v.as_str())
            .and_then(|d| {
                let s = d.trim();
                if s.len() >= 4 {
                    s[..4].parse::<u32>().ok()
                } else {
                    None
                }
            });

        // Replace 'none' magic string with NULL (None)
        let poster_path = json
            .get("poster_path")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|p| !p.is_empty() && p != "none" && p != "null");

        let ext = json.get("external_ids");
        let imdb_id = ext
            .and_then(|e| e.get("imdb_id"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "none" && s != "null");

        let tvdb_id = ext.and_then(|e| e.get("tvdb_id")).and_then(|v| {
            if let Some(n) = v.as_i64() {
                Some(n.to_string())
            } else if let Some(s) = v.as_str() {
                let trimmed = s.trim();
                if trimmed.is_empty() || trimmed == "null" {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            } else {
                None
            }
        });

        FetchTmdbOutcome::Success(FetchedTmdbShow {
            title,
            original_title,
            poster_path,
            release_year,
            overview,
            imdb_id,
            tvdb_id,
        })
    }
}

/// Extracted TMDB show details with external IDs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FetchedTmdbShow {
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub poster_path: Option<String>,
    pub release_year: Option<u32>,
    pub overview: Option<String>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<String>,
}

/// Result outcome of `fetch_tmdb_show`.
#[derive(Debug, PartialEq, Eq)]
pub enum FetchTmdbOutcome {
    Success(FetchedTmdbShow),
    Throttled,
    NotFound,
    Failed(String),
}

#[async_trait]
impl CatalogEnricher for TmdbPrefetcher {
    async fn prefetch_metadata(
        &self,
        store: &dyn CatalogStore,
        limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        batch::prefetch_metadata(self, store, limit).await
    }

    async fn cache_remote_images(
        &self,
        store: &dyn CatalogStore,
        image_store: &dyn ImageCacheStore,
        limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        batch::cache_remote_images(self, store, image_store, limit).await
    }

    async fn enrich_query(
        &self,
        query_str: &str,
        store: Arc<dyn CatalogStore>,
        image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let api_key_opt = self.resolve_api_key().await;
        let ctx = query::QueryEnrichContext {
            client: &self.client,
            base_url: &self.base_url,
            image_base_url: &self.image_base_url,
            api_key: api_key_opt,
            in_flight: &self.in_flight,
        };
        query::enrich_query_shows(ctx, query_str, store, image_store).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tmdb_prefetcher_builder_and_defaults() {
        assert_eq!(
            TmdbPrefetcher::default().rate_limit_delay(),
            Duration::from_millis(250)
        );
        assert_eq!(TmdbPrefetcher::default().concurrency(), 1);
        assert!(TmdbPrefetcher::default().download_images());
        let custom = TmdbPrefetcher::new()
            .with_client(reqwest::Client::new())
            .with_base_url("https://custom.tmdb.org/3")
            .with_image_base_url("https://custom.tmdb.org/img")
            .with_api_key("secret-key")
            .with_rate_limit_delay(Duration::from_millis(100))
            .with_concurrency(4)
            .with_download_images(false);

        assert_eq!(custom.base_url, "https://custom.tmdb.org/3");
        assert_eq!(custom.image_base_url, "https://custom.tmdb.org/img");
        assert_eq!(custom.api_key.as_deref(), Some("secret-key"));
        assert_eq!(custom.rate_limit_delay(), Duration::from_millis(100));
        assert_eq!(custom.concurrency(), 4);
        assert!(!custom.download_images());
    }
}
