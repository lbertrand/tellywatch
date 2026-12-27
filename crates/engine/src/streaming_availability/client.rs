use std::collections::{HashMap, HashSet};
use std::time::Duration;

use shared::models::EngineError;

use crate::pure::availability::uk_today_from_epoch_secs;
use crate::pure::daily_export::{format_rfc3339, parse_rfc3339_to_timestamp};
use crate::pure::streaming_availability::{
    is_back_catalogue_drop, StreamingAvailabilityParser, StreamingUpcomingDrop,
};
use crate::traits::StreamingAvailabilityStore;

pub const DEFAULT_MOTN_BASE_URL: &str = "https://api.movieofthenight.com/v4";
pub const RAPIDAPI_MOTN_BASE_URL: &str = "https://streaming-availability.p.rapidapi.com";
pub const DEFAULT_MOTN_TIMEOUT_SECS: u64 = 20;
pub const STREAMING_AVAILABILITY_COOLDOWN_SECS: u64 = 86_400; // 24 hours
const MAX_PAGES_PER_ITEM_TYPE: usize = 4;
const MAX_NOW_EPISODE_PAGES: usize = 10;
const BOXSET_BACK_CATALOGUE_THRESHOLD: usize = 10;
const BULK_SINGLE_SHOW_THRESHOLD: usize = 15;

/// HTTP client for Movie of the Night Streaming Availability API v4 (`/changes`).
#[derive(Debug, Clone)]
pub struct StreamingAvailabilityClient {
    client: reqwest::Client,
    base_url_override: Option<String>,
}

impl Default for StreamingAvailabilityClient {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamingAvailabilityClient {
    /// Creates a new `StreamingAvailabilityClient` with default timeout.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_MOTN_TIMEOUT_SECS))
            .user_agent(concat!("tellywatch/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        Self {
            client,
            base_url_override: None,
        }
    }

    /// Sets a custom `reqwest::Client`.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Sets a custom base URL (useful for integration testing with mock servers).
    pub fn with_base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url_override = Some(url.into());
        self
    }

    fn effective_base_url(&self, use_rapidapi: bool) -> &str {
        if let Some(ref custom) = self.base_url_override {
            return custom.trim_end_matches('/');
        }
        if use_rapidapi {
            RAPIDAPI_MOTN_BASE_URL
        } else {
            DEFAULT_MOTN_BASE_URL
        }
    }

    /// Fetches upcoming series releases across `season`, `show`, and `episode` item types.
    /// Individual item-type failures are isolated when at least one item type succeeds.
    pub async fn fetch_upcoming_changes(
        &self,
        api_key: &str,
        use_rapidapi: bool,
        region: &str,
        catalogs: &[&str],
    ) -> Result<Vec<StreamingUpcomingDrop>, EngineError> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "Streaming Availability API key is empty".to_string(),
            ));
        }

        let base = self.effective_base_url(use_rapidapi);
        let endpoint = format!("{base}/changes");
        let country = if region.trim().eq_ignore_ascii_case("UK") {
            "gb".to_string()
        } else {
            region.trim().to_ascii_lowercase()
        };
        let catalogs_param = catalogs.join(",");

        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let current_year = uk_today_from_epoch_secs(now_secs)
            .get(..4)
            .and_then(|y| y.parse::<i64>().ok())
            .unwrap_or(2026);

        let mut all_drops = Vec::new();
        let mut seen_ids = HashSet::new();
        let mut any_succeeded = false;
        let mut last_error: Option<EngineError> = None;

        for item_type in ["season", "show"] {
            if self
                .fetch_item_type_pass(
                    &endpoint,
                    trimmed_key,
                    use_rapidapi,
                    &country,
                    item_type,
                    &catalogs_param,
                    MAX_PAGES_PER_ITEM_TYPE,
                    current_year,
                    &mut all_drops,
                    &mut seen_ids,
                    &mut last_error,
                )
                .await?
            {
                any_succeeded = true;
            }
        }

        if catalogs.is_empty() {
            if self
                .fetch_item_type_pass(
                    &endpoint,
                    trimmed_key,
                    use_rapidapi,
                    &country,
                    "episode",
                    "",
                    MAX_PAGES_PER_ITEM_TYPE,
                    current_year,
                    &mut all_drops,
                    &mut seen_ids,
                    &mut last_error,
                )
                .await?
            {
                any_succeeded = true;
            }
        } else {
            let non_now: Vec<&str> = catalogs
                .iter()
                .copied()
                .filter(|c| !c.eq_ignore_ascii_case("now"))
                .collect();
            let has_now = catalogs.iter().any(|c| c.eq_ignore_ascii_case("now"));

            if !non_now.is_empty() {
                let non_now_param = non_now.join(",");
                if self
                    .fetch_item_type_pass(
                        &endpoint,
                        trimmed_key,
                        use_rapidapi,
                        &country,
                        "episode",
                        &non_now_param,
                        MAX_PAGES_PER_ITEM_TYPE,
                        current_year,
                        &mut all_drops,
                        &mut seen_ids,
                        &mut last_error,
                    )
                    .await?
                {
                    any_succeeded = true;
                }
            }

            if has_now
                && self
                    .fetch_item_type_pass(
                        &endpoint,
                        trimmed_key,
                        use_rapidapi,
                        &country,
                        "episode",
                        "now",
                        MAX_NOW_EPISODE_PAGES,
                        current_year,
                        &mut all_drops,
                        &mut seen_ids,
                        &mut last_error,
                    )
                    .await?
            {
                any_succeeded = true;
            }
        }

        if !any_succeeded {
            return Err(last_error.unwrap_or_else(|| {
                EngineError::ConnectionFailed("Streaming Availability sync failed".to_string())
            }));
        }

        Ok(all_drops)
    }

    #[allow(clippy::too_many_arguments)]
    async fn fetch_item_type_pass(
        &self,
        endpoint: &str,
        trimmed_key: &str,
        use_rapidapi: bool,
        country: &str,
        item_type: &str,
        catalogs_param: &str,
        max_pages: usize,
        current_year: i64,
        all_drops: &mut Vec<StreamingUpcomingDrop>,
        seen_ids: &mut HashSet<String>,
        last_error: &mut Option<EngineError>,
    ) -> Result<bool, EngineError> {
        let mut cursor: Option<String> = None;
        let mut from_ts: Option<u64> = None;
        let mut item_type_ok = true;
        let mut total_counts_by_day: HashMap<(String, u64), usize> = HashMap::new();
        let mut back_catalogue_counts_by_day: HashMap<(String, u64), usize> = HashMap::new();

        for _page in 0..max_pages {
            let mut req = self
                .client
                .get(endpoint)
                .header(reqwest::header::ACCEPT, "application/json")
                .query(&[
                    ("country", country),
                    ("change_type", "upcoming"),
                    ("item_type", item_type),
                    ("show_type", "series"),
                    ("order_direction", "asc"),
                ]);

            if !catalogs_param.is_empty() {
                req = req.query(&[("catalogs", catalogs_param)]);
            }
            if let Some(ts) = from_ts {
                req = req.query(&[("from", ts.to_string())]);
            }
            if let Some(ref cur) = cursor {
                req = req.query(&[("cursor", cur.as_str())]);
            }

            if use_rapidapi {
                req = req
                    .header("X-RapidAPI-Key", trimmed_key)
                    .header("X-RapidAPI-Host", "streaming-availability.p.rapidapi.com");
            } else {
                req = req.header("X-API-Key", trimmed_key);
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    let msg = e.to_string().replace(trimmed_key, "[REDACTED]");
                    *last_error = Some(EngineError::ConnectionFailed(format!(
                        "Streaming Availability request failed ({item_type}): {msg}"
                    )));
                    item_type_ok = false;
                    break;
                }
            };

            let status = resp.status();
            if status == reqwest::StatusCode::UNAUTHORIZED
                || status == reqwest::StatusCode::FORBIDDEN
            {
                return Err(EngineError::ConnectionFailed(format!(
                    "Streaming Availability API unauthorized (HTTP {})",
                    status.as_u16()
                )));
            }
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                *last_error = Some(EngineError::ConnectionFailed(
                    "Streaming Availability API rate limited (HTTP 429)".to_string(),
                ));
                item_type_ok = false;
                break;
            }
            if !status.is_success() {
                *last_error = Some(EngineError::ConnectionFailed(format!(
                    "Streaming Availability API returned HTTP {}",
                    status.as_u16()
                )));
                item_type_ok = false;
                break;
            }

            let body = match resp.text().await {
                Ok(b) => b,
                Err(e) => {
                    let msg = e.to_string().replace(trimmed_key, "[REDACTED]");
                    *last_error = Some(EngineError::ConnectionFailed(format!(
                        "Failed to read Streaming Availability response: {msg}"
                    )));
                    item_type_ok = false;
                    break;
                }
            };

            let parsed = match StreamingAvailabilityParser::parse_changes_page(&body) {
                Ok(p) => p,
                Err(e) => {
                    *last_error = Some(EngineError::DatabaseError(e));
                    item_type_ok = false;
                    break;
                }
            };

            let page_all_back_catalogue = !parsed.drops.is_empty()
                && parsed.drops.len() >= BOXSET_BACK_CATALOGUE_THRESHOLD
                && parsed
                    .min_timestamp
                    .zip(parsed.max_timestamp)
                    .is_some_and(|(min_ts, max_ts)| min_ts / 86_400 == max_ts / 86_400)
                && parsed
                    .drops
                    .iter()
                    .all(|d| is_back_catalogue_drop(d, current_year));

            for drop in parsed.drops {
                if item_type == "episode" {
                    let show_key = drop
                        .tmdb_id
                        .clone()
                        .unwrap_or_else(|| drop.show_title.to_ascii_lowercase());
                    let day_bucket = drop.timestamp / 86_400;
                    let key = (show_key, day_bucket);
                    *total_counts_by_day.entry(key.clone()).or_insert(0) += 1;
                    if is_back_catalogue_drop(&drop, current_year) {
                        *back_catalogue_counts_by_day.entry(key).or_insert(0) += 1;
                    }
                }
                if seen_ids.insert(drop.id.clone()) {
                    all_drops.push(drop);
                }
            }

            if parsed.has_more {
                if item_type == "episode" {
                    if let Some(max_ts) = parsed.max_timestamp {
                        let max_day = max_ts / 86_400;
                        let next_from = (max_day + 1).saturating_mul(86_400);
                        if next_from > from_ts.unwrap_or(0) {
                            let has_back_catalogue_flood =
                                back_catalogue_counts_by_day.iter().any(|((_, day), &cnt)| {
                                    *day == max_day && cnt >= BOXSET_BACK_CATALOGUE_THRESHOLD
                                });
                            let has_bulk_single_show_flood =
                                total_counts_by_day.iter().any(|((_, day), &cnt)| {
                                    *day == max_day && cnt >= BULK_SINGLE_SHOW_THRESHOLD
                                });
                            if page_all_back_catalogue
                                || has_back_catalogue_flood
                                || has_bulk_single_show_flood
                            {
                                tracing::debug!(
                                    catalogs = catalogs_param,
                                    jumped_from = next_from,
                                    "Streaming Availability episode pass jumping past boxset flood"
                                );
                                from_ts = Some(next_from);
                                cursor = None;
                                continue;
                            }
                        }
                    }
                }
                if let Some(next) = parsed.next_cursor {
                    cursor = Some(next);
                    continue;
                }
            }
            break;
        }

        if !item_type_ok {
            if let Some(ref err) = last_error {
                tracing::warn!("Streaming Availability partial fetch warning ({item_type}): {err}");
            }
        }

        Ok(item_type_ok)
    }

    /// Syncs upcoming Streaming Availability drops into `store` with a 24h cooldown unless `force` is true.
    #[allow(clippy::too_many_arguments)]
    pub async fn sync_upcoming_changes(
        &self,
        api_key: &str,
        use_rapidapi: bool,
        region: &str,
        catalogs: &[&str],
        store: &dyn StreamingAvailabilityStore,
        force: bool,
    ) -> Result<usize, EngineError> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Ok(0);
        }

        let norm_region = region.trim().to_uppercase();
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let existing_meta = store.get_streaming_availability_sync_metadata().await?;
        if !force {
            if let Some(ref meta) = existing_meta {
                if meta.region.eq_ignore_ascii_case(&norm_region) && meta.item_count > 0 {
                    if let Some(last_secs) = parse_rfc3339_to_timestamp(&meta.last_synced_at) {
                        if now_secs.saturating_sub(last_secs) < STREAMING_AVAILABILITY_COOLDOWN_SECS
                        {
                            tracing::info!(
                                "Streaming Availability sync skipped: last sync occurred within 24-hour cooldown"
                            );
                            return Ok(meta.item_count as usize);
                        }
                    }
                }
            }
        }

        let drops = self
            .fetch_upcoming_changes(trimmed_key, use_rapidapi, &norm_region, catalogs)
            .await?;

        if drops.is_empty()
            && existing_meta
                .as_ref()
                .is_some_and(|meta| meta.item_count > 0)
        {
            return Err(EngineError::ConnectionFailed(
                "Streaming Availability returned 0 upcoming drops; keeping existing cache"
                    .to_string(),
            ));
        }

        let now_iso = format_rfc3339(now_secs);
        store
            .replace_streaming_upcoming_drops(&norm_region, &drops, &now_iso)
            .await
    }
}
