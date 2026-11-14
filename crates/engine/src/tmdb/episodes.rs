use futures::StreamExt;
use shared::models::{
    EngineError, EpisodeBatchOutcome, EpisodePrefetchOutcome, EpisodeRecord, EpisodeSyncStatus,
    SeasonSummary,
};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::traits::{ConfigStore, WatchlistStore};

pub const DEFAULT_TMDB_API_BASE_URL: &str = "https://api.themoviedb.org/3";
pub const DEFAULT_EPISODE_BATCH_LIMIT: usize = 50;
pub const DEFAULT_EPISODE_RATE_LIMIT_DELAY_MS: u64 = 250;
pub const DEFAULT_EPISODE_PREFETCH_CONCURRENCY: usize = 4;

/// Controlled batch Episode prefetcher and ingestion engine.
#[derive(Clone)]
pub struct EpisodePrefetcher {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) api_key: Option<String>,
    pub(crate) config_store: Option<Arc<dyn ConfigStore>>,
    pub(crate) rate_limit_delay: Duration,
    pub(crate) concurrency: usize,
    pub(crate) priority_tx: mpsc::Sender<String>,
    pub(crate) priority_rx: Arc<tokio::sync::Mutex<mpsc::Receiver<String>>>,
}

impl Default for EpisodePrefetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl EpisodePrefetcher {
    /// Creates a new `EpisodePrefetcher` with standard defaults and dual priority queue channels.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();

        let (priority_tx, priority_rx) = mpsc::channel(100);

        Self {
            client,
            base_url: DEFAULT_TMDB_API_BASE_URL.to_string(),
            api_key: None,
            config_store: None,
            rate_limit_delay: Duration::from_millis(DEFAULT_EPISODE_RATE_LIMIT_DELAY_MS),
            concurrency: DEFAULT_EPISODE_PREFETCH_CONCURRENCY,
            priority_tx,
            priority_rx: Arc::new(tokio::sync::Mutex::new(priority_rx)),
        }
    }

    /// Sets a custom reqwest client.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Sets the TMDB API base URL.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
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

    /// Sets the rate limit delay between requests.
    pub fn with_rate_limit_delay(mut self, delay: Duration) -> Self {
        self.rate_limit_delay = delay;
        self
    }

    /// Returns the configured rate limit delay.
    pub fn rate_limit_delay(&self) -> Duration {
        self.rate_limit_delay
    }

    /// Sets maximum external concurrency using stream buffer_unordered.
    pub fn with_concurrency(mut self, concurrency: usize) -> Self {
        self.concurrency = concurrency.max(1);
        self
    }

    /// Returns the configured concurrency level.
    pub fn concurrency(&self) -> usize {
        self.concurrency
    }

    /// Returns the channel sender for queueing priority shows (e.g. from watchlist additions).
    pub fn priority_sender(&self) -> mpsc::Sender<String> {
        self.priority_tx.clone()
    }

    /// Resolves the TMDB API key from direct configuration or config store.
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

    /// Fetches all seasons and episodes for a single show from TMDB and writes them atomically into SQLite.
    pub async fn prefetch_show_episodes(
        &self,
        store: &dyn WatchlistStore,
        show_id: &str,
    ) -> Result<EpisodePrefetchOutcome, EngineError> {
        let api_key_opt = self.resolve_api_key().await;
        let base = self.base_url.trim_end_matches('/');

        // 1. Fetch TV show details (/3/tv/{id}) to discover seasons list
        let mut show_url = format!("{base}/tv/{show_id}");
        if let Some(ref key) = api_key_opt {
            show_url.push_str(&format!("?api_key={key}"));
        }

        let show_response = match self.client.get(&show_url).send().await {
            Ok(response) => response,
            Err(e) => {
                if e.is_timeout() || e.is_connect() {
                    warn!("Episode prefetch network connection error for show {show_id}: {e}");
                    return Ok(EpisodePrefetchOutcome::OfflineQueued);
                }
                return Err(EngineError::ConnectionFailed(e.to_string()));
            }
        };

        if show_response.status() == reqwest::StatusCode::NOT_FOUND {
            info!("TMDB show {show_id} returned 404 Not Found, marking unavailable");
            store
                .mark_episodes_status(show_id, EpisodeSyncStatus::Unavailable)
                .await?;
            return Ok(EpisodePrefetchOutcome::Unavailable);
        }

        if show_response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
            || show_response.status().is_server_error()
        {
            warn!(
                "TMDB returned throttled status code: {}",
                show_response.status()
            );
            return Ok(EpisodePrefetchOutcome::OfflineQueued);
        }

        if !show_response.status().is_success() {
            if show_response.status().is_client_error() {
                store
                    .mark_episodes_status(show_id, EpisodeSyncStatus::Unavailable)
                    .await?;
                return Ok(EpisodePrefetchOutcome::Unavailable);
            }
            return Err(EngineError::ConnectionFailed(format!(
                "HTTP {}",
                show_response.status()
            )));
        }

        let show_json: serde_json::Value = match show_response.json().await {
            Ok(json_value) => json_value,
            Err(e) => return Err(EngineError::DatabaseError(e.to_string())),
        };

        let seasons_raw = show_json
            .get("seasons")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let mut seasons: Vec<SeasonSummary> = Vec::new();
        let mut season_numbers: Vec<u32> = Vec::new();

        for season_value in &seasons_raw {
            let season_number = season_value
                .get("season_number")
                .and_then(|n| n.as_u64())
                .unwrap_or(0) as u32;
            let episode_count = season_value
                .get("episode_count")
                .and_then(|n| n.as_u64())
                .unwrap_or(0) as u32;
            let name = season_value
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("Season")
                .to_string();

            seasons.push(SeasonSummary {
                season_number,
                episode_count,
                name,
                poster_url: season_value
                    .get("poster_path")
                    .and_then(|p| p.as_str())
                    .map(|p| {
                        format!(
                            "https://image.tmdb.org/t/p/w500{}",
                            p.trim_start_matches('/')
                        )
                    }),
                overview: season_value
                    .get("overview")
                    .and_then(|o| o.as_str())
                    .map(ToString::to_string),
            });
            season_numbers.push(season_number);
        }

        // Fetch seasons in reverse numerical order (newest/latest seasons first, specials/season 0 last)
        season_numbers.sort_by(|a, b| match (*a == 0, *b == 0) {
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            _ => b.cmp(a),
        });

        // 2. Fetch all season details (/3/tv/{id}/season/{season_number}) with bounded concurrency
        let client = &self.client;
        let base_url = &self.base_url;
        let delay = self.rate_limit_delay;
        let api_key = api_key_opt.as_deref();

        let mut season_stream = futures::stream::iter(season_numbers)
            .map(|season_num| async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let mut url = format!(
                    "{}/tv/{}/season/{}",
                    base_url.trim_end_matches('/'),
                    show_id,
                    season_num
                );
                if let Some(key) = api_key {
                    url.push_str(&format!("?api_key={key}"));
                }
                let season_response = match client.get(&url).send().await {
                    Ok(response) => response,
                    Err(e) => {
                        warn!("Failed season {season_num} fetch for show {show_id}: {e}");
                        return (season_num, None);
                    }
                };
                if !season_response.status().is_success() {
                    warn!(
                        "Season {season_num} returned non-success HTTP {}: show {show_id}",
                        season_response.status()
                    );
                    return (season_num, None);
                }
                let season_json: serde_json::Value = match season_response.json().await {
                    Ok(json_value) => json_value,
                    Err(_) => return (season_num, None),
                };
                (season_num, Some(season_json))
            })
            .buffer_unordered(self.concurrency);

        let mut all_episodes: Vec<EpisodeRecord> = Vec::new();

        while let Some((season_num, maybe_json)) = season_stream.next().await {
            if let Some(season_json) = maybe_json {
                if let Some(episodes_array) = season_json.get("episodes").and_then(|v| v.as_array())
                {
                    for episode_value in episodes_array {
                        let episode_number = episode_value
                            .get("episode_number")
                            .and_then(|n| n.as_u64())
                            .unwrap_or(0) as u32;
                        let name = episode_value
                            .get("name")
                            .and_then(|n| n.as_str())
                            .unwrap_or("Episode")
                            .to_string();
                        let air_date = episode_value
                            .get("air_date")
                            .and_then(|d| d.as_str())
                            .map(|s| s.to_string());
                        let overview = episode_value
                            .get("overview")
                            .and_then(|o| o.as_str())
                            .map(|s| s.to_string());
                        let still_path = episode_value
                            .get("still_path")
                            .and_then(|s| s.as_str())
                            .map(|s| s.to_string());
                        let runtime = episode_value
                            .get("runtime")
                            .and_then(|r| r.as_u64())
                            .map(|r| r as u32);

                        all_episodes.push(EpisodeRecord {
                            show_id: show_id.to_string(),
                            season_number: season_num,
                            episode_number,
                            name,
                            air_date,
                            overview,
                            still_path,
                            runtime,
                        });
                    }
                }
            }
        }

        let episodes_stored = all_episodes.len() as u32;
        store
            .upsert_seasons_and_episodes_bulk(show_id, &seasons, &all_episodes)
            .await?;

        Ok(EpisodePrefetchOutcome::Success { episodes_stored })
    }

    /// Runs a batch cycle: first drains priority watchlist shows, then fetches background catalog shows missing episodes.
    pub async fn run_batch_cycle(
        &self,
        store: &dyn WatchlistStore,
        limit: usize,
    ) -> Result<EpisodeBatchOutcome, EngineError> {
        let mut outcome = EpisodeBatchOutcome::default();

        // 1. Process priority shows from Watchlist queue first
        let mut priority_shows = Vec::new();
        {
            let mut rx = self.priority_rx.lock().await;
            while let Ok(show_id) = rx.try_recv() {
                priority_shows.push(show_id);
            }
        }

        for show_id in priority_shows {
            match self.prefetch_show_episodes(store, &show_id).await {
                Ok(EpisodePrefetchOutcome::Success { episodes_stored }) => {
                    outcome.shows_processed += 1;
                    outcome.episodes_stored += episodes_stored as usize;
                }
                Ok(EpisodePrefetchOutcome::Unavailable) => {
                    outcome.shows_processed += 1;
                    outcome.unavailable += 1;
                }
                Ok(EpisodePrefetchOutcome::OfflineQueued) => {
                    outcome.skipped += 1;
                }
                Ok(EpisodePrefetchOutcome::AlreadyCurrent) => {
                    outcome.skipped += 1;
                }
                Err(err) => {
                    warn!("Priority prefetch error for show {show_id}: {err}");
                    outcome.skipped += 1;
                }
            }
        }

        // 2. Fetch catalog shows missing episodes up to remaining limit
        let remaining_limit = limit.saturating_sub(outcome.shows_processed);
        if remaining_limit == 0 {
            return Ok(outcome);
        }

        let missing_show_ids = store.get_shows_missing_episodes(remaining_limit).await?;
        if missing_show_ids.is_empty() {
            return Ok(outcome);
        }

        let mut stream = futures::stream::iter(missing_show_ids)
            .map(|show_id| async move {
                let res = self.prefetch_show_episodes(store, &show_id).await;
                (show_id, res)
            })
            .buffer_unordered(self.concurrency);

        while let Some((_show_id, res)) = stream.next().await {
            match res {
                Ok(EpisodePrefetchOutcome::Success { episodes_stored }) => {
                    outcome.shows_processed += 1;
                    outcome.episodes_stored += episodes_stored as usize;
                }
                Ok(EpisodePrefetchOutcome::Unavailable) => {
                    outcome.shows_processed += 1;
                    outcome.unavailable += 1;
                }
                Ok(EpisodePrefetchOutcome::OfflineQueued) => {
                    outcome.skipped += 1;
                }
                Ok(EpisodePrefetchOutcome::AlreadyCurrent) => {
                    outcome.skipped += 1;
                }
                Err(e) => {
                    warn!("Error processing catalog show in batch cycle: {e}");
                    outcome.skipped += 1;
                }
            }
        }

        Ok(outcome)
    }
}
