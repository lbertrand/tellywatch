use async_trait::async_trait;
use serde::Deserialize;
use shared::models::{EngineError, ProviderInfo, ScheduleItem};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::pure::availability::uk_today_from_epoch_secs;
use crate::traits::{CatalogStore, ExternalProviderSource, ScheduleProvider, SubscriptionStore};

pub const DEFAULT_TVMAZE_BASE_URL: &str = "https://api.tvmaze.com";
pub const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Production TVMaze API client implementing `ScheduleProvider`.
#[derive(Clone)]
pub struct TvMazeClient {
    client: reqwest::Client,
    base_url: String,
    catalog_store: Option<Arc<dyn CatalogStore>>,
    lookahead_days: usize,
    include_web_schedule: bool,
    request_delay: Duration,
}

impl std::fmt::Debug for TvMazeClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TvMazeClient")
            .field("client", &self.client)
            .field("base_url", &self.base_url)
            .field("has_catalog_store", &self.catalog_store.is_some())
            .field("lookahead_days", &self.lookahead_days)
            .field("include_web_schedule", &self.include_web_schedule)
            .field("request_delay", &self.request_delay)
            .finish()
    }
}

impl Default for TvMazeClient {
    fn default() -> Self {
        Self::new()
    }
}

impl TvMazeClient {
    /// Creates a new `TvMazeClient` targeting the default TVMaze base URL.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TVMAZE_BASE_URL.to_string(),
            catalog_store: None,
            lookahead_days: 1,
            include_web_schedule: false,
            request_delay: Duration::ZERO,
        }
    }

    /// Sets an optional catalog store for IMDb show deduplication.
    pub fn with_catalog_store(mut self, catalog_store: Arc<dyn CatalogStore>) -> Self {
        self.catalog_store = Some(catalog_store);
        self
    }

    /// Configures how many days ahead (`>= 1`) to fetch from TVMaze schedules.
    pub fn with_lookahead_days(mut self, days: usize) -> Self {
        self.lookahead_days = days.max(1);
        self
    }

    /// Enables or disables fetching `/schedule/web` alongside linear `/schedule`.
    pub fn with_web_schedule(mut self, enabled: bool) -> Self {
        self.include_web_schedule = enabled;
        self
    }

    /// Sets a pacing delay between consecutive multi-day TVMaze HTTP requests.
    pub fn with_request_delay(mut self, delay: Duration) -> Self {
        self.request_delay = delay;
        self
    }

    /// Sets a custom base URL (useful for integration testing with mock servers).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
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

#[derive(Debug, Deserialize)]
struct TvMazeEmbedded {
    show: Option<TvMazeShow>,
}

#[derive(Debug, Deserialize)]
struct TvMazeEpisode {
    id: i64,
    url: Option<String>,
    name: Option<String>,
    season: Option<u32>,
    number: Option<u32>,
    #[serde(rename = "type")]
    episode_type: Option<String>,
    airdate: Option<String>,
    airtime: Option<String>,
    show: Option<TvMazeShow>,
    #[serde(rename = "_embedded")]
    embedded: Option<TvMazeEmbedded>,
}

impl TvMazeEpisode {
    fn take_show(&mut self) -> Option<TvMazeShow> {
        self.show
            .take()
            .or_else(|| self.embedded.take().and_then(|e| e.show))
    }
}

#[derive(Debug, Deserialize)]
struct TvMazeExternals {
    imdb: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TvMazeShow {
    #[allow(dead_code)]
    id: i64,
    url: Option<String>,
    name: Option<String>,
    #[serde(rename = "type")]
    show_type: Option<String>,
    image: Option<TvMazeImage>,
    network: Option<TvMazeNetwork>,
    #[serde(rename = "webChannel")]
    web_channel: Option<TvMazeNetwork>,
    #[serde(rename = "officialSite")]
    official_site: Option<String>,
    externals: Option<TvMazeExternals>,
}

#[derive(Debug, Deserialize)]
struct TvMazeImage {
    medium: Option<String>,
    original: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TvMazeCountry {
    code: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TvMazeNetwork {
    id: Option<i64>,
    name: Option<String>,
    country: Option<TvMazeCountry>,
}

fn is_relevant_web_channel(network: &TvMazeNetwork, region: &str) -> bool {
    let target = if region.eq_ignore_ascii_case("UK") {
        "GB"
    } else {
        region.trim()
    };
    if let Some(code) = network
        .country
        .as_ref()
        .and_then(|c| c.code.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return code.eq_ignore_ascii_case(target)
            || (target.eq_ignore_ascii_case("GB") && code.eq_ignore_ascii_case("UK"));
    }

    network
        .name
        .as_deref()
        .is_some_and(shared::models::is_global_svod_network)
}

/// Maps a TV network or web channel name to a canonical UK provider tuple:
/// `(provider_id, provider_name, is_free_to_air)`
pub fn map_network_to_uk_provider(name: &str) -> Option<(&'static str, &'static str, bool)> {
    let lower = name.trim().to_lowercase();
    let is_international_bbc = lower.contains("america")
        || lower.contains("canada")
        || lower.contains("australia")
        || lower.contains("world")
        || lower.contains("select")
        || lower.contains("brit");
    if (lower == "bbc"
        || lower.starts_with("bbc ")
        || lower.contains("cbbc")
        || lower.contains("cbeebies"))
        && !is_international_bbc
    {
        Some(("bbc_iplayer", "BBC iPlayer", true))
    } else if lower.contains("itv") || lower.contains("stv") {
        Some(("itvx", "ITVX", true))
    } else if lower.contains("channel 4")
        || lower.contains("channel4")
        || lower.contains("e4")
        || lower.contains("more4")
        || lower.contains("film4")
        || lower.contains("4seven")
    {
        Some(("channel4", "Channel 4", true))
    } else if lower == "5"
        || lower.contains("channel 5")
        || lower.contains("channel5")
        || lower == "my5"
        || lower == "my 5"
        || lower.contains("5star")
        || lower.contains("5 star")
        || lower.contains("5usa")
        || lower.contains("5 usa")
        || lower.contains("5action")
        || lower.contains("5drama")
        || lower.contains("5select")
    {
        Some(("channel5", "Channel 5", true))
    } else if ((lower == "sky" || lower.starts_with("sky ")) && lower != "sky store")
        || matches!(
            lower.as_str(),
            "u&alibi" | "alibi" | "u&gold" | "comedy central" | "crime & investigation"
        )
    {
        Some(("sky_tv", "Sky TV", false))
    } else if matches!(
        lower.as_str(),
        "u" | "uktv play" | "u&w" | "u&yesterday" | "u&drama" | "u&dave" | "u&eden"
    ) {
        Some(("uktv_play", "UKTV Play", true))
    } else if lower.contains("netflix") {
        Some(("netflix_uk", "Netflix UK", false))
    } else if lower.contains("disney")
        || lower.contains("hulu")
        || lower == "fx"
        || lower == "fxx"
        || lower.starts_with("national geographic")
        || lower.starts_with("nat geo")
    {
        Some(("disney_plus_uk", "Disney+ UK", false))
    } else if lower.contains("apple") {
        Some(("apple_tv_plus", "Apple TV+", false))
    } else if lower.contains("prime") || lower.contains("amazon") || lower.contains("freevee") {
        Some(("prime_video_uk", "Prime Video UK", false))
    } else if lower == "now" || lower == "now tv" || lower.starts_with("now ") {
        Some(("now_tv", "NOW", false))
    } else if lower.contains("paramount") {
        Some(("paramount_plus", "Paramount+", false))
    } else if lower.contains("hbo max") || lower == "max" || lower == "hbo" {
        Some(("hbo_max", "HBO Max", false))
    } else if lower.contains("mgm+") || lower.contains("mgm plus") {
        Some(("mgm_plus", "MGM+", false))
    } else if matches!(
        lower.as_str(),
        "discovery" | "discovery+" | "discovery plus" | "quest" | "tlc"
    ) {
        Some(("discovery_plus", "Discovery+", false))
    } else {
        None
    }
}

/// Resolved provider identity for a TVMaze network or web channel.
#[derive(Debug, Clone)]
struct ResolvedProvider {
    id: String,
    name: String,
    is_free_to_air: bool,
}

/// Builds the stable external ID and display name for a TVMaze network/web channel.
/// Web channels live in a separate TVMaze ID namespace, so they are prefixed.
fn external_key(network: &TvMazeNetwork, is_web_channel: bool) -> Option<(String, String)> {
    let key = match (network.id, network.name.as_deref()) {
        (Some(id), _) if is_web_channel => format!("webchannel:{id}"),
        (Some(id), _) => id.to_string(),
        (None, Some(name)) => format!("name:{name}"),
        (None, None) => return None,
    };
    let name = network
        .name
        .clone()
        .unwrap_or_else(|| format!("TVMaze network {key}"));
    Some((key, name))
}

impl TvMazeClient {
    async fn fetch_json_episodes(
        &self,
        endpoint: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<TvMazeEpisode>, EngineError> {
        let mut attempts = 0usize;
        let response = loop {
            let resp = self
                .client
                .get(endpoint)
                .query(query)
                .send()
                .await
                .map_err(|error| {
                    EngineError::ConnectionFailed(format!("TVMaze request failed: {error}"))
                })?;

            if resp.status().as_u16() == 429 && attempts == 0 {
                attempts += 1;
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
            break resp;
        };

        if !response.status().is_success() {
            return Err(EngineError::DatabaseError(format!(
                "TVMaze API returned status: {}",
                response.status()
            )));
        }

        response.json().await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to parse TVMaze response: {error}"))
        })
    }

    async fn map_episodes_into_items(
        &self,
        episodes: Vec<TvMazeEpisode>,
        region: &str,
        providers: &[ProviderInfo],
        subscription_store: &dyn SubscriptionStore,
        collector: &mut ScheduleBatchCollector,
        web_only_filter: bool,
    ) -> Result<(), EngineError> {
        for mut ep in episodes {
            if ep
                .episode_type
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case("insignificant_special"))
            {
                continue;
            }
            let Some(show) = ep.take_show() else {
                continue;
            };
            if show
                .show_type
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case("news"))
            {
                continue;
            }
            let network_ref = if web_only_filter {
                show.web_channel
                    .as_ref()
                    .filter(|wc| is_relevant_web_channel(wc, region))
                    .map(|w| (w, true))
            } else {
                show.network
                    .as_ref()
                    .filter(|n| n.id.is_some() || n.name.is_some())
                    .map(|n| (n, false))
                    .or_else(|| show.web_channel.as_ref().map(|w| (w, true)))
            };
            let Some((network, is_web_channel)) = network_ref else {
                continue;
            };
            let Some((key, _)) = external_key(network, is_web_channel) else {
                continue;
            };

            let provider = match collector.resolved_cache.get(&(is_web_channel, key.clone())) {
                Some(provider) => provider.clone(),
                None => {
                    let Some(provider) = Self::resolve_provider(
                        network,
                        is_web_channel,
                        region,
                        providers,
                        subscription_store,
                    )
                    .await?
                    else {
                        continue;
                    };
                    collector
                        .resolved_cache
                        .insert((is_web_channel, key), provider.clone());
                    provider
                }
            };

            let item_id = format!("tvmaze_{}", ep.id);
            if !collector.seen_ids.insert(item_id.clone()) {
                continue;
            }

            let poster_url = show
                .image
                .as_ref()
                .and_then(|img| img.medium.clone().or_else(|| img.original.clone()));

            let deep_link = show
                .official_site
                .clone()
                .or_else(|| show.url.clone())
                .or_else(|| ep.url.clone());

            let original_network_name = network.name.clone();
            let imdb_id_opt = show
                .externals
                .as_ref()
                .and_then(|ext| ext.imdb.as_deref())
                .filter(|s| !s.trim().is_empty());
            let matched_show_id =
                if let (Some(imdb), Some(store)) = (imdb_id_opt, &self.catalog_store) {
                    store.get_show_id_by_imdb(imdb).await.unwrap_or(None)
                } else {
                    None
                };

            let is_special = ep
                .episode_type
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case("significant_special"))
                || ep.number.is_none()
                || ep.number == Some(0)
                || ep.season.is_none()
                || ep.season == Some(0);
            let (season_number, episode_number) = if is_special {
                (0, 0)
            } else {
                (ep.season.unwrap_or(0), ep.number.unwrap_or(0))
            };

            collector.items.push(ScheduleItem {
                id: item_id,
                show_title: show.name.unwrap_or_else(|| "Unknown Show".to_string()),
                episode_title: ep.name.unwrap_or_else(|| "TBA".to_string()),
                season_number,
                episode_number,
                air_date: ep.airdate.unwrap_or_default(),
                air_time: ep.airtime.unwrap_or_default(),
                provider_id: provider.id,
                provider_name: provider.name,
                is_free_to_air: provider.is_free_to_air,
                deep_link,
                poster_url,
                description: None,
                network_name: original_network_name,
                show_id: matched_show_id,
            });
        }
        Ok(())
    }

    async fn resolve_provider(
        network: &TvMazeNetwork,
        is_web_channel: bool,
        region: &str,
        providers: &[ProviderInfo],
        subscription_store: &dyn SubscriptionStore,
    ) -> Result<Option<ResolvedProvider>, EngineError> {
        let Some((key, name)) = external_key(network, is_web_channel) else {
            return Ok(None);
        };

        let mapped = subscription_store
            .find_provider_by_external_id(ExternalProviderSource::TvMaze, &key)
            .await?;
        let (id, info_name, provider_type) = match mapped {
            Some(id) => match providers.iter().find(|p| p.id == id) {
                Some(p) => (id, p.name.clone(), p.provider_type.clone()),
                None => (id, name, "dynamic".to_string()),
            },
            None => {
                let p = subscription_store
                    .upsert_provider_with_external_id(
                        ExternalProviderSource::TvMaze,
                        &key,
                        &name,
                        None,
                        region,
                    )
                    .await?;
                (p.id, p.name, p.provider_type)
            }
        };

        Ok(Some(ResolvedProvider {
            id,
            name: info_name,
            is_free_to_air: provider_type == "seeded",
        }))
    }
}

#[derive(Default)]
struct ScheduleBatchCollector {
    resolved_cache: HashMap<(bool, String), ResolvedProvider>,
    seen_ids: HashSet<String>,
    items: Vec<ScheduleItem>,
}

#[async_trait]
impl ScheduleProvider for TvMazeClient {
    async fn fetch_schedule(
        &self,
        region: &str,
        providers: &[ProviderInfo],
        subscription_store: &dyn SubscriptionStore,
    ) -> Result<Vec<ScheduleItem>, EngineError> {
        let base = self.base_url.trim_end_matches('/');
        let linear_endpoint = format!("{base}/schedule");
        let web_endpoint = format!("{base}/schedule/web");

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let dates: Vec<String> = (0..self.lookahead_days)
            .map(|offset| uk_today_from_epoch_secs(now_secs + (offset as u64) * 86_400))
            .collect();

        let mut collector = ScheduleBatchCollector::default();

        if self.lookahead_days == 1 {
            let episodes = self
                .fetch_json_episodes(&linear_endpoint, &[("country", region)])
                .await?;
            self.map_episodes_into_items(
                episodes,
                region,
                providers,
                subscription_store,
                &mut collector,
                false,
            )
            .await?;
        } else {
            for (idx, date_str) in dates.iter().enumerate() {
                if idx > 0 && !self.request_delay.is_zero() {
                    tokio::time::sleep(self.request_delay).await;
                }
                match self
                    .fetch_json_episodes(
                        &linear_endpoint,
                        &[("country", region), ("date", date_str)],
                    )
                    .await
                {
                    Ok(episodes) => {
                        self.map_episodes_into_items(
                            episodes,
                            region,
                            providers,
                            subscription_store,
                            &mut collector,
                            false,
                        )
                        .await?;
                    }
                    Err(e) if idx == 0 => return Err(e),
                    Err(e) => {
                        tracing::warn!(
                            "TVMaze linear schedule fetch failed for {region} on {date_str}: {e}"
                        );
                    }
                }
            }
        }

        if self.include_web_schedule {
            for date_str in &dates {
                if !self.request_delay.is_zero() {
                    tokio::time::sleep(self.request_delay).await;
                }
                match self
                    .fetch_json_episodes(&web_endpoint, &[("date", date_str)])
                    .await
                {
                    Ok(episodes) => {
                        self.map_episodes_into_items(
                            episodes,
                            region,
                            providers,
                            subscription_store,
                            &mut collector,
                            true,
                        )
                        .await?;
                    }
                    Err(e) => {
                        tracing::warn!("TVMaze web schedule fetch failed for {date_str}: {e}");
                    }
                }
            }
        }

        Ok(collector.items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_map_network_to_uk_provider_all_variants() {
        assert_eq!(
            map_network_to_uk_provider("BBC One"),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(
            map_network_to_uk_provider("CBBC"),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(
            map_network_to_uk_provider("CBeebies"),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(
            map_network_to_uk_provider("ITV1"),
            Some(("itvx", "ITVX", true))
        );
        assert_eq!(
            map_network_to_uk_provider("STV"),
            Some(("itvx", "ITVX", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Channel 4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("E4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("More4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Film4"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("4seven"),
            Some(("channel4", "Channel 4", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Sky Atlantic"),
            Some(("sky_tv", "Sky TV", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Netflix"),
            Some(("netflix_uk", "Netflix UK", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Disney+"),
            Some(("disney_plus_uk", "Disney+ UK", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Apple TV+"),
            Some(("apple_tv_plus", "Apple TV+", false))
        );
        assert_eq!(
            map_network_to_uk_provider("Amazon Prime Video"),
            Some(("prime_video_uk", "Prime Video UK", false))
        );
        assert_eq!(
            map_network_to_uk_provider("NOW"),
            Some(("now_tv", "NOW", false))
        );
        assert_eq!(
            map_network_to_uk_provider("5"),
            Some(("channel5", "Channel 5", true))
        );
        assert_eq!(
            map_network_to_uk_provider("Channel 5"),
            Some(("channel5", "Channel 5", true))
        );
        assert_eq!(
            map_network_to_uk_provider("BBC Alba"),
            Some(("bbc_iplayer", "BBC iPlayer", true))
        );
        assert_eq!(map_network_to_uk_provider("BBC America"), None);
        assert_eq!(
            map_network_to_uk_provider("U&alibi"),
            Some(("sky_tv", "Sky TV", false))
        );
        assert_eq!(
            map_network_to_uk_provider("U&W"),
            Some(("uktv_play", "UKTV Play", true))
        );
        assert_eq!(map_network_to_uk_provider("Sundance Now"), None);
        assert_eq!(map_network_to_uk_provider("Eros Now"), None);
        assert_eq!(
            map_network_to_uk_provider("HBO Max"),
            Some(("hbo_max", "HBO Max", false))
        );
        assert_eq!(
            map_network_to_uk_provider("MGM+"),
            Some(("mgm_plus", "MGM+", false))
        );
        assert_eq!(map_network_to_uk_provider("Unknown Foreign Net"), None);
    }

    #[test]
    fn test_client_builder_methods() {
        let client = TvMazeClient::new()
            .with_base_url("https://custom.tvmaze.com")
            .with_timeout(Duration::from_secs(5))
            .with_client(reqwest::Client::new());

        assert_eq!(client.base_url(), "https://custom.tvmaze.com");

        let default_client = TvMazeClient::default();
        assert_eq!(default_client.base_url(), DEFAULT_TVMAZE_BASE_URL);
    }

    #[tokio::test]
    async fn test_client_error_responses() {
        use axum::{http::StatusCode, routing::get, Router};

        let app = Router::new()
            .route(
                "/error/schedule",
                get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "Server Error") }),
            )
            .route(
                "/bad_json/schedule",
                get(|| async { (StatusCode::OK, "not-json") }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let store = crate::mock::MockSubscriptionStore::new();
        let error_client = TvMazeClient::new().with_base_url(format!("http://{addr}/error"));
        let err_res = error_client.fetch_schedule("GB", &[], &store).await;
        assert!(err_res.is_err());

        let bad_json_client = TvMazeClient::new().with_base_url(format!("http://{addr}/bad_json"));
        let bad_json_res = bad_json_client.fetch_schedule("GB", &[], &store).await;
        assert!(bad_json_res.is_err());

        handle.abort();
    }

    #[tokio::test]
    async fn test_skips_news_bulletins_and_keeps_scripted_shows() {
        use axum::{routing::get, Json, Router};

        let payload = serde_json::json!([
            {
                "id": 1001,
                "name": "Lunchtime Bulletin",
                "season": 2026,
                "number": 256,
                "type": "regular",
                "airdate": "2026-12-28",
                "airtime": "13:40",
                "show": {
                    "id": 5001,
                    "name": "5 News at Lunchtime",
                    "type": "News",
                    "network": { "id": 135, "name": "5", "country": { "code": "GB" } }
                }
            },
            {
                "id": 1002,
                "name": "Premiere",
                "season": 2,
                "number": 1,
                "type": "regular",
                "airdate": "2026-12-28",
                "airtime": "21:00",
                "show": {
                    "id": 5002,
                    "name": "The Drama",
                    "type": "Scripted",
                    "network": { "id": 135, "name": "5", "country": { "code": "GB" } }
                }
            }
        ]);

        let app = Router::new().route(
            "/schedule",
            get(move || async move { Json(payload.clone()) }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let store = crate::mock::MockSubscriptionStore::new();
        let client = TvMazeClient::new()
            .with_base_url(format!("http://{addr}"))
            .with_lookahead_days(1);
        let items = client.fetch_schedule("GB", &[], &store).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].show_title, "The Drama");

        handle.abort();
    }
}
