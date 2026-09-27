use async_trait::async_trait;
use shared::models::{EngineError, PrefetchOutcome, ShowSearchResult};
use std::sync::Arc;
use std::time::Duration;

use crate::traits::{
    CatalogEnricher, CatalogStore, ConfigStore, ImageCacheStore, ShowMetadataUpdate,
};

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
        let mut pending_batch = Vec::new();

        for id in unhydrated_ids {
            let poster_filename = format!("{id}.jpg");

            // Check if poster is already cached on local disk
            if image_store
                .has_poster(&poster_filename)
                .await
                .unwrap_or(false)
            {
                let local_url = format!("/api/v1/images/posters/{poster_filename}");
                pending_batch.push(ShowMetadataUpdate {
                    id,
                    poster_url: Some(local_url),
                    ..Default::default()
                });
                if pending_batch.len() >= 10 {
                    store.update_shows_metadata_batch(&pending_batch).await?;
                    pending_batch.clear();
                }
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

            let poster_to_save = if let Some(poster_ref) = poster_path_or_url {
                let download_url =
                    if poster_ref.starts_with("http://") || poster_ref.starts_with("https://") {
                        poster_ref
                    } else {
                        format!(
                            "{}/{}",
                            self.image_base_url.trim_end_matches('/'),
                            poster_ref.trim_start_matches('/')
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
                        if status.is_success() {
                            match resp.bytes().await {
                                Ok(bytes) => match image_store
                                    .save_poster_bytes(&poster_filename, &bytes)
                                    .await
                                {
                                    Ok(local_url) => {
                                        shows_enriched += 1;
                                        Some(local_url)
                                    }
                                    Err(_) => None,
                                },
                                Err(_) => break,
                            }
                        } else {
                            skipped += 1;
                            Some("none".to_string())
                        }
                    }
                    Err(_) => break,
                }
            } else {
                skipped += 1;
                Some("none".to_string())
            };

            if let Some(p_url) = poster_to_save {
                pending_batch.push(ShowMetadataUpdate {
                    id,
                    poster_url: Some(p_url),
                    release_year,
                    overview,
                });
                if pending_batch.len() >= 10 {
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
        query: &str,
        store: Arc<dyn CatalogStore>,
        image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let trimmed = query.trim();
        if trimmed.len() < 2 {
            return Ok(Vec::new());
        }
        let mut results = store.search_shows(trimmed).await?;
        let api_key_opt = self.resolve_api_key().await;

        let mut shows_needing_enrichment = Vec::new();
        {
            let mut in_flight_guard = self.in_flight.lock().await;
            for show in &mut results {
                let filename = format!("{}.jpg", show.id);
                let has_local_poster = matches!(image_store.has_poster(&filename).await, Ok(true));
                if has_local_poster {
                    let local_url = format!("/api/v1/images/posters/{filename}");
                    show.poster_url = Some(local_url);
                }

                let needs_metadata = show.release_year.is_none() || show.overview.is_none();
                if (!has_local_poster || needs_metadata) && !in_flight_guard.contains(&show.id) {
                    in_flight_guard.insert(show.id.clone());
                    shows_needing_enrichment.push((show.clone(), has_local_poster));
                }
            }
        }

        if !shows_needing_enrichment.is_empty() {
            let client = self.client.clone();
            let store = store.clone();
            let image_store = image_store.clone();
            let base_url = self.base_url.clone();
            let image_base_url = self.image_base_url.clone();
            let in_flight = self.in_flight.clone();

            tokio::spawn(async move {
                let semaphore = Arc::new(tokio::sync::Semaphore::new(3));
                let mut join_set = tokio::task::JoinSet::new();

                for (show_ref, has_local_poster_ref) in &shows_needing_enrichment {
                    let sem = semaphore.clone();
                    let client = client.clone();
                    let image_store = image_store.clone();
                    let base_url = base_url.clone();
                    let image_base_url = image_base_url.clone();
                    let api_key_opt = api_key_opt.clone();
                    let show = show_ref.clone();
                    let has_local_poster = *has_local_poster_ref;

                    join_set.spawn(async move {
                        let _permit = sem.acquire().await.ok()?;
                        let filename = format!("{}.jpg", show.id);

                        if let Some(ref remote_url) = show
                            .poster_url
                            .as_deref()
                            .filter(|u| !u.starts_with("/api/v1/images/posters/"))
                        {
                            let download_url = if remote_url.starts_with("http://")
                                || remote_url.starts_with("https://")
                            {
                                remote_url.to_string()
                            } else {
                                format!(
                                    "{}/{}",
                                    image_base_url.trim_end_matches('/'),
                                    remote_url.trim_start_matches('/')
                                )
                            };

                            let mut saved_poster_url = None;
                            if let Ok(resp) = client.get(&download_url).send().await {
                                if resp.status().is_success() {
                                    if let Ok(bytes) = resp.bytes().await {
                                        if let Ok(local_url) =
                                            image_store.save_poster_bytes(&filename, &bytes).await
                                        {
                                            saved_poster_url = Some(local_url);
                                        }
                                    }
                                }
                            }

                            if saved_poster_url.is_some()
                                || show.release_year.is_some()
                                || show.overview.is_some()
                            {
                                return Some(ShowMetadataUpdate {
                                    id: show.id,
                                    poster_url: saved_poster_url,
                                    release_year: show.release_year,
                                    overview: show.overview,
                                });
                            }
                        } else if let Some(ref api_key) = api_key_opt {
                            let tv_url = format!(
                                "{}/tv/{}?api_key={api_key}",
                                base_url.trim_end_matches('/'),
                                show.id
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
                                            .or(show.release_year);
                                        let fetched_overview = json
                                            .get("overview")
                                            .and_then(|v| v.as_str())
                                            .map(|o| o.to_string())
                                            .or(show.overview);

                                        let mut local_poster_url = if has_local_poster {
                                            Some(format!("/api/v1/images/posters/{filename}"))
                                        } else {
                                            None
                                        };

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
                                                                .save_poster_bytes(
                                                                    &filename, &bytes,
                                                                )
                                                                .await
                                                            {
                                                                local_poster_url = Some(saved_url);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }

                                        return Some(ShowMetadataUpdate {
                                            id: show.id,
                                            poster_url: local_poster_url,
                                            release_year: fetched_year,
                                            overview: fetched_overview,
                                        });
                                    }
                                }
                            }
                        }

                        None
                    });
                }

                let mut updates = Vec::new();
                while let Some(res) = join_set.join_next().await {
                    if let Ok(Some(update)) = res {
                        updates.push(update);
                    }
                }

                if !updates.is_empty() {
                    let _ = store.update_shows_metadata_batch(&updates).await;
                }

                let mut in_flight_guard = in_flight.lock().await;
                for (show, _) in &shows_needing_enrichment {
                    in_flight_guard.remove(&show.id);
                }
            });
        }

        Ok(results)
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
        let custom = TmdbPrefetcher::new()
            .with_client(reqwest::Client::new())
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
