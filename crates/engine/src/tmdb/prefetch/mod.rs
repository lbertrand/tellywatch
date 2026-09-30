use async_trait::async_trait;
use futures::StreamExt;
use shared::models::{EngineError, PrefetchOutcome, ShowSearchResult};
use std::sync::Arc;
use std::time::Duration;

use crate::traits::{
    CatalogEnricher, CatalogStore, ConfigStore, ImageCacheStore, ShowMetadataUpdate,
};

pub mod query;

pub const DEFAULT_TMDB_API_BASE_URL: &str = "https://api.themoviedb.org/3";
pub const DEFAULT_TMDB_IMAGE_BASE_URL: &str = "https://image.tmdb.org/t/p/w500";
pub const DEFAULT_RATE_LIMIT_DELAY_MS: u64 = 250;
pub const DEFAULT_PREFETCH_CONCURRENCY: usize = 1;

/// TMDB prefetch worker downloading metadata and poster images for unhydrated shows.
#[derive(Clone)]
pub struct TmdbPrefetcher {
    client: reqwest::Client,
    base_url: String,
    image_base_url: String,
    api_key: Option<String>,
    config_store: Option<Arc<dyn ConfigStore>>,
    rate_limit_delay: Duration,
    concurrency: usize,
    in_flight: Arc<tokio::sync::Mutex<std::collections::HashSet<String>>>,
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
}

#[derive(Debug, PartialEq, Eq)]
enum ShowOutcome {
    Enriched,
    Skipped,
    Throttled,
    Failed,
}

async fn process_show(
    client: &reqwest::Client,
    base_url: &str,
    image_base_url: &str,
    api_key_opt: Option<&str>,
    image_store: &dyn ImageCacheStore,
    show: ShowSearchResult,
) -> (Option<ShowMetadataUpdate>, ShowOutcome) {
    let poster_filename = format!("{}.jpg", show.id);

    // Check if poster is already cached on local disk
    if image_store
        .has_poster(&poster_filename)
        .await
        .unwrap_or(false)
    {
        let local_url = format!("/api/v1/images/posters/{poster_filename}");
        let update = ShowMetadataUpdate {
            id: show.id,
            poster_url: Some(local_url),
            ..Default::default()
        };
        return (Some(update), ShowOutcome::Skipped);
    }

    let mut poster_path_or_url = show.poster_url;
    let mut release_year = show.release_year;
    let mut overview = show.overview;

    // If metadata or poster path is missing, fetch from TMDB API
    if poster_path_or_url.is_none() || overview.is_none() || release_year.is_none() {
        let mut api_url = format!("{}/tv/{}", base_url.trim_end_matches('/'), show.id);
        if let Some(key) = api_key_opt {
            api_url.push_str(&format!("?api_key={key}"));
        }

        match client.get(&api_url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    tracing::warn!("TMDB API rate limit (429) hit during prefetch");
                    return (None, ShowOutcome::Throttled);
                }
                if status.is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        if let Some(p) = json.get("poster_path").and_then(|v| v.as_str()) {
                            poster_path_or_url = Some(p.to_string());
                        }
                        if overview.is_none() {
                            if let Some(ov) = json.get("overview").and_then(|v| v.as_str()) {
                                overview = Some(ov.to_string());
                            }
                        }
                        if release_year.is_none() {
                            if let Some(first_air) =
                                json.get("first_air_date").and_then(|v| v.as_str())
                            {
                                if first_air.len() >= 4 {
                                    release_year = first_air[..4].parse::<u32>().ok();
                                }
                            }
                        }
                    }
                }
            }
            Err(error) => {
                tracing::info!(
                    "Network disconnected during TMDB API show details request: {error}"
                );
                return (None, ShowOutcome::Failed);
            }
        }
    }

    let (poster_to_save, outcome) = if let Some(ref poster_ref) = poster_path_or_url {
        let download_url =
            if poster_ref.starts_with("http://") || poster_ref.starts_with("https://") {
                poster_ref.to_string()
            } else {
                format!(
                    "{}/{}",
                    image_base_url.trim_end_matches('/'),
                    poster_ref.trim_start_matches('/')
                )
            };

        match client.get(&download_url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    tracing::warn!("TMDB image CDN rate limit (429) hit");
                    return (None, ShowOutcome::Throttled);
                }
                if status.is_success() {
                    match resp.bytes().await {
                        Ok(bytes) => {
                            match image_store
                                .save_poster_bytes(&poster_filename, &bytes)
                                .await
                            {
                                Ok(local_url) => (Some(local_url), ShowOutcome::Enriched),
                                Err(_) => (None, ShowOutcome::Failed),
                            }
                        }
                        Err(_) => (None, ShowOutcome::Failed),
                    }
                } else {
                    (Some("none".to_string()), ShowOutcome::Skipped)
                }
            }
            Err(_) => (None, ShowOutcome::Failed),
        }
    } else {
        (Some("none".to_string()), ShowOutcome::Skipped)
    };

    if let Some(p_url) = poster_to_save {
        (
            Some(ShowMetadataUpdate {
                id: show.id,
                poster_url: Some(p_url),
                release_year,
                overview,
            }),
            outcome,
        )
    } else {
        (None, outcome)
    }
}

#[async_trait]
impl CatalogEnricher for TmdbPrefetcher {
    async fn prefetch_top_popular(
        &self,
        store: &dyn CatalogStore,
        image_store: &dyn ImageCacheStore,
        limit: usize,
    ) -> Result<PrefetchOutcome, EngineError> {
        let api_key_opt = self.resolve_api_key().await;
        let unhydrated_shows = store.get_unhydrated_shows_metadata(limit).await?;
        if unhydrated_shows.is_empty() {
            return Ok(PrefetchOutcome {
                shows_enriched: 0,
                skipped: 0,
                is_throttled: false,
            });
        }

        let mut shows_enriched = 0;
        let mut skipped = 0;
        let mut is_throttled = false;
        let mut pending_batch = Vec::new();

        let mut stream = futures::stream::iter(unhydrated_shows)
            .map(|show| {
                let client = &self.client;
                let base_url = &self.base_url;
                let image_base_url = &self.image_base_url;
                let api_key = api_key_opt.as_deref();
                let rate_limit_delay = self.rate_limit_delay;
                async move {
                    if !rate_limit_delay.is_zero() {
                        tokio::time::sleep(rate_limit_delay).await;
                    }
                    process_show(client, base_url, image_base_url, api_key, image_store, show).await
                }
            })
            .buffer_unordered(self.concurrency);

        while let Some((update_opt, outcome)) = stream.next().await {
            match outcome {
                ShowOutcome::Enriched => shows_enriched += 1,
                ShowOutcome::Skipped => skipped += 1,
                ShowOutcome::Throttled => {
                    is_throttled = true;
                    if let Some(update) = update_opt {
                        pending_batch.push(update);
                    }
                    break;
                }
                ShowOutcome::Failed => {}
            }

            if let Some(update) = update_opt {
                pending_batch.push(update);
                if pending_batch.len() >= 50 {
                    store.update_shows_metadata_batch(&pending_batch).await?;
                    pending_batch.clear();
                }
            }
        }

        if !pending_batch.is_empty() {
            store.update_shows_metadata_batch(&pending_batch).await?;
        }

        Ok(PrefetchOutcome {
            shows_enriched,
            skipped,
            is_throttled,
        })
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
        let custom = TmdbPrefetcher::new()
            .with_client(reqwest::Client::new())
            .with_base_url("https://custom.tmdb.org/3")
            .with_image_base_url("https://custom.tmdb.org/img")
            .with_api_key("secret-key")
            .with_rate_limit_delay(Duration::from_millis(100))
            .with_concurrency(4);

        assert_eq!(custom.base_url, "https://custom.tmdb.org/3");
        assert_eq!(custom.image_base_url, "https://custom.tmdb.org/img");
        assert_eq!(custom.api_key.as_deref(), Some("secret-key"));
        assert_eq!(custom.rate_limit_delay(), Duration::from_millis(100));
        assert_eq!(custom.concurrency(), 4);
    }
}
