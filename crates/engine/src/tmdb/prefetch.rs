use async_trait::async_trait;
use shared::models::{EngineError, PrefetchOutcome, ShowSearchResult};
use std::sync::Arc;
use std::time::Duration;

use crate::traits::{CatalogEnricher, CatalogStore, ConfigStore, ImageCacheStore};

pub const DEFAULT_TMDB_API_BASE_URL: &str = "https://api.themoviedb.org/3";
pub const DEFAULT_TMDB_IMAGE_BASE_URL: &str = "https://image.tmdb.org/t/p/w500";
pub const DEFAULT_RATE_LIMIT_DELAY_MS: u64 = 250; // 4 requests per second

/// TMDB prefetch worker downloading metadata and poster images for unhydrated shows.
#[derive(Clone)]
pub struct TmdbPrefetcher {
    client: reqwest::Client,
    base_url: String,
    image_base_url: String,
    api_key: Option<String>,
    config_store: Option<Arc<dyn ConfigStore>>,
    rate_limit_delay: Duration,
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

    /// Resolves the TMDB API key from direct configuration or the backing config store.
    pub async fn resolve_api_key(&self) -> Option<String> {
        if let Some(ref key) = self.api_key {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Some(ref store) = self.config_store {
            if let Ok(Some(key)) = store.get_tmdb_api_key().await {
                let trimmed = key.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        None
    }

    /// Configures the rate limit delay between external HTTP requests (default 250ms for 4 req/sec).
    pub fn with_rate_limit_delay(mut self, delay: Duration) -> Self {
        self.rate_limit_delay = delay;
        self
    }

    /// Returns the configured rate limit delay.
    pub fn rate_limit_delay(&self) -> Duration {
        self.rate_limit_delay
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
        let unhydrated_ids = store.get_unhydrated_popular_shows(limit).await?;
        let mut shows_enriched = 0;
        let mut skipped = 0;
        let mut is_throttled = false;

        for id in unhydrated_ids {
            let poster_filename = format!("{id}.jpg");

            // Check if poster is already cached on local disk
            if image_store
                .has_poster(&poster_filename)
                .await
                .unwrap_or(false)
            {
                let local_url = format!("/api/v1/images/posters/{poster_filename}");
                let _ = store
                    .update_show_metadata(&id, Some(&local_url), None, None)
                    .await;
                skipped += 1;
                continue;
            }

            // Enforce max 4 requests/sec rate limit spacing
            if !self.rate_limit_delay.is_zero() {
                tokio::time::sleep(self.rate_limit_delay).await;
            }

            let show_opt = store.get_show_by_id(&id).await?;
            let mut poster_path_or_url = show_opt.as_ref().and_then(|s| s.poster_url.clone());
            let mut release_year = show_opt.as_ref().and_then(|s| s.release_year);
            let mut overview = show_opt.as_ref().and_then(|s| s.overview.clone());

            // If metadata or poster path is missing, fetch from TMDB API
            if poster_path_or_url.is_none() || overview.is_none() || release_year.is_none() {
                let mut api_url = format!("{}/tv/{id}", self.base_url.trim_end_matches('/'));
                if let Some(ref key) = api_key_opt {
                    api_url.push_str(&format!("?api_key={key}"));
                }

                match self.client.get(&api_url).send().await {
                    Ok(resp) => {
                        let status = resp.status();
                        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                            tracing::warn!("TMDB API rate limit (429) hit during prefetch");
                            is_throttled = true;
                            break;
                        }
                        if status.is_success() {
                            if let Ok(json) = resp.json::<serde_json::Value>().await {
                                if let Some(p) = json.get("poster_path").and_then(|v| v.as_str()) {
                                    poster_path_or_url = Some(p.to_string());
                                }
                                if overview.is_none() {
                                    if let Some(ov) = json.get("overview").and_then(|v| v.as_str())
                                    {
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
                        break;
                    }
                }
            }

            let Some(poster_ref) = poster_path_or_url else {
                skipped += 1;
                continue;
            };

            let download_url =
                if poster_ref.starts_with("http://") || poster_ref.starts_with("https://") {
                    poster_ref
                } else {
                    format!(
                        "{}{}{}",
                        self.image_base_url.trim_end_matches('/'),
                        if poster_ref.starts_with('/') { "" } else { "/" },
                        poster_ref
                    )
                };

            match self.client.get(&download_url).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                        tracing::warn!("TMDB image CDN rate limit (429) hit");
                        is_throttled = true;
                        break;
                    }
                    if !status.is_success() {
                        skipped += 1;
                        continue;
                    }

                    match resp.bytes().await {
                        Ok(bytes) => {
                            let local_url = image_store
                                .save_poster_bytes(&poster_filename, &bytes)
                                .await?;
                            store
                                .update_show_metadata(
                                    &id,
                                    Some(&local_url),
                                    release_year,
                                    overview.as_deref(),
                                )
                                .await?;
                            shows_enriched += 1;
                        }
                        Err(error) => {
                            tracing::info!("Failed reading poster image bytes: {error}");
                            break;
                        }
                    }
                }
                Err(error) => {
                    tracing::info!("Network disconnected during poster image download: {error}");
                    break;
                }
            }
        }

        Ok(PrefetchOutcome {
            shows_enriched,
            skipped,
            is_throttled,
        })
    }

    async fn enrich_query(
        &self,
        query: &str,
        store: Arc<dyn CatalogStore>,
        image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let mut results = store.search_shows(query).await?;
        let api_key_opt = self.resolve_api_key().await;

        for show in &mut results {
            let filename = format!("{}.jpg", show.id);
            let has_local_poster = matches!(image_store.has_poster(&filename).await, Ok(true));
            if has_local_poster {
                let local_url = format!("/api/v1/images/posters/{filename}");
                show.poster_url = Some(local_url);
            }

            if !has_local_poster || show.release_year.is_none() || show.overview.is_none() {
                if let Some(ref remote_url) = show
                    .poster_url
                    .clone()
                    .filter(|u| !u.starts_with("/api/v1/images/posters/"))
                {
                    let download_url = if remote_url.starts_with("http://")
                        || remote_url.starts_with("https://")
                    {
                        remote_url.clone()
                    } else {
                        format!(
                            "{}{}{}",
                            self.image_base_url.trim_end_matches('/'),
                            if remote_url.starts_with('/') { "" } else { "/" },
                            remote_url
                        )
                    };

                    let client = self.client.clone();
                    let store = store.clone();
                    let image_store = image_store.clone();
                    let show_id = show.id.clone();
                    let release_year = show.release_year;
                    let overview = show.overview.clone();

                    tokio::spawn(async move {
                        if let Ok(resp) = client.get(&download_url).send().await {
                            if resp.status().is_success() {
                                if let Ok(bytes) = resp.bytes().await {
                                    if let Ok(local_url) =
                                        image_store.save_poster_bytes(&filename, &bytes).await
                                    {
                                        let _ = store
                                            .update_show_metadata(
                                                &show_id,
                                                Some(&local_url),
                                                release_year,
                                                overview.as_deref(),
                                            )
                                            .await;
                                    }
                                }
                            }
                        }
                    });
                } else if let Some(ref api_key) = api_key_opt {
                    let client = self.client.clone();
                    let store = store.clone();
                    let image_store = image_store.clone();
                    let show_id = show.id.clone();
                    let base_url = self.base_url.clone();
                    let image_base_url = self.image_base_url.clone();
                    let api_key = api_key.clone();
                    let existing_year = show.release_year;
                    let existing_overview = show.overview.clone();

                    tokio::spawn(async move {
                        let tv_url = format!(
                            "{}/tv/{show_id}?api_key={api_key}",
                            base_url.trim_end_matches('/')
                        );
                        if let Ok(resp) = client.get(&tv_url).send().await {
                            if resp.status().is_success() {
                                if let Ok(json) = resp.json::<serde_json::Value>().await {
                                    let fetched_poster = json
                                        .get("poster_path")
                                        .and_then(|v| v.as_str())
                                        .map(|p| p.to_string());
                                    let fetched_year = json
                                        .get("first_air_date")
                                        .and_then(|v| v.as_str())
                                        .and_then(|d| {
                                            let s = d.trim();
                                            if s.len() >= 4 {
                                                s[..4].parse::<u32>().ok()
                                            } else {
                                                None
                                            }
                                        })
                                        .or(existing_year);
                                    let fetched_overview = json
                                        .get("overview")
                                        .and_then(|v| v.as_str())
                                        .map(|o| o.to_string())
                                        .or(existing_overview);

                                    let mut local_poster_url = None;
                                    if !has_local_poster {
                                        if let Some(ref path) = fetched_poster {
                                            let download_url = format!(
                                                "{}{}{}",
                                                image_base_url.trim_end_matches('/'),
                                                if path.starts_with('/') { "" } else { "/" },
                                                path
                                            );
                                            if let Ok(img_resp) =
                                                client.get(&download_url).send().await
                                            {
                                                if img_resp.status().is_success() {
                                                    if let Ok(bytes) = img_resp.bytes().await {
                                                        if let Ok(saved_url) = image_store
                                                            .save_poster_bytes(&filename, &bytes)
                                                            .await
                                                        {
                                                            local_poster_url = Some(saved_url);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    let _ = store
                                        .update_show_metadata(
                                            &show_id,
                                            local_poster_url.as_deref(),
                                            fetched_year,
                                            fetched_overview.as_deref(),
                                        )
                                        .await;
                                }
                            }
                        }
                    });
                }
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tmdb_prefetcher_builder_and_defaults() {
        let default_prefetcher = TmdbPrefetcher::default();
        assert_eq!(
            default_prefetcher.rate_limit_delay(),
            Duration::from_millis(250)
        );

        let custom_client = reqwest::Client::new();
        let custom = TmdbPrefetcher::new()
            .with_client(custom_client)
            .with_base_url("https://custom.tmdb.org/3")
            .with_image_base_url("https://custom.tmdb.org/img")
            .with_api_key("secret-key")
            .with_rate_limit_delay(Duration::from_millis(100));

        assert_eq!(custom.base_url, "https://custom.tmdb.org/3");
        assert_eq!(custom.image_base_url, "https://custom.tmdb.org/img");
        assert_eq!(custom.api_key.as_deref(), Some("secret-key"));
        assert_eq!(custom.rate_limit_delay(), Duration::from_millis(100));
    }
}
