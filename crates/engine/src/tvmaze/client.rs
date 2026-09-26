use async_trait::async_trait;
use serde::Deserialize;
use shared::models::{EngineError, ScheduleItem};
use std::time::Duration;

use crate::traits::ScheduleProvider;

pub const DEFAULT_TVMAZE_BASE_URL: &str = "https://api.tvmaze.com";
pub const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Production TVMaze API client implementing `ScheduleProvider`.
#[derive(Debug, Clone)]
pub struct TvMazeClient {
    client: reqwest::Client,
    base_url: String,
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
        }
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
struct TvMazeEpisode {
    id: i64,
    url: Option<String>,
    name: Option<String>,
    season: Option<u32>,
    number: Option<u32>,
    airdate: Option<String>,
    airtime: Option<String>,
    show: Option<TvMazeShow>,
}

#[derive(Debug, Deserialize)]
struct TvMazeShow {
    #[allow(dead_code)]
    id: i64,
    url: Option<String>,
    name: Option<String>,
    image: Option<TvMazeImage>,
    network: Option<TvMazeNetwork>,
    #[serde(rename = "webChannel")]
    web_channel: Option<TvMazeNetwork>,
    #[serde(rename = "officialSite")]
    official_site: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TvMazeImage {
    medium: Option<String>,
    original: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TvMazeNetwork {
    name: Option<String>,
}

/// Maps a TV network or web channel name to a canonical UK provider tuple:
/// `(provider_id, provider_name, is_free_to_air)`
pub fn map_network_to_uk_provider(name: &str) -> Option<(&'static str, &'static str, bool)> {
    let lower = name.to_lowercase();
    if lower.contains("bbc") || lower.contains("cbbc") || lower.contains("cbeebies") {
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
    } else if lower.contains("sky") {
        Some(("sky_tv", "Sky TV", false))
    } else if lower.contains("netflix") {
        Some(("netflix_uk", "Netflix UK", false))
    } else if lower.contains("disney") {
        Some(("disney_plus_uk", "Disney+ UK", false))
    } else if lower.contains("apple") {
        Some(("apple_tv_plus", "Apple TV+", false))
    } else if lower.contains("prime") || lower.contains("amazon") {
        Some(("prime_video_uk", "Prime Video UK", false))
    } else if lower.contains("now") {
        Some(("now_tv", "NOW", false))
    } else if lower.contains("paramount") {
        Some(("paramount_plus", "Paramount+", false))
    } else {
        None
    }
}

#[async_trait]
impl ScheduleProvider for TvMazeClient {
    async fn fetch_uk_schedule(&self) -> Result<Vec<ScheduleItem>, EngineError> {
        let endpoint = format!(
            "{}/schedule?country=GB",
            self.base_url.trim_end_matches('/')
        );
        let response = self.client.get(&endpoint).send().await.map_err(|error| {
            EngineError::ConnectionFailed(format!("TVMaze request failed: {error}"))
        })?;

        if !response.status().is_success() {
            return Err(EngineError::DatabaseError(format!(
                "TVMaze API returned status: {}",
                response.status()
            )));
        }

        let episodes: Vec<TvMazeEpisode> = response.json().await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to parse TVMaze response: {error}"))
        })?;

        let mut items = Vec::new();
        for ep in episodes {
            let Some(show) = ep.show else { continue };
            let network_name = show
                .network
                .as_ref()
                .and_then(|n| n.name.as_deref())
                .or_else(|| show.web_channel.as_ref().and_then(|w| w.name.as_deref()));

            let Some(name) = network_name else { continue };
            let Some((provider_id, provider_name, is_free_to_air)) =
                map_network_to_uk_provider(name)
            else {
                continue;
            };

            let poster_url = show
                .image
                .as_ref()
                .and_then(|img| img.medium.clone().or_else(|| img.original.clone()));

            let deep_link = show
                .official_site
                .clone()
                .or_else(|| show.url.clone())
                .or_else(|| ep.url.clone());

            let item = ScheduleItem {
                id: format!("tvmaze_{}", ep.id),
                show_title: show.name.unwrap_or_else(|| "Unknown Show".to_string()),
                episode_title: ep.name.unwrap_or_else(|| "TBA".to_string()),
                season_number: ep.season.unwrap_or(1),
                episode_number: ep.number.unwrap_or(1),
                air_date: ep.airdate.unwrap_or_default(),
                air_time: ep.airtime.unwrap_or_default(),
                provider_id: provider_id.to_string(),
                provider_name: provider_name.to_string(),
                is_free_to_air,
                deep_link,
                poster_url,
                description: None,
            };
            items.push(item);
        }

        Ok(items)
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
        assert_eq!(map_network_to_uk_provider("HBO Max"), None);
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

        let error_client = TvMazeClient::new().with_base_url(format!("http://{addr}/error"));
        let err_res = error_client.fetch_uk_schedule().await;
        assert!(err_res.is_err());

        let bad_json_client = TvMazeClient::new().with_base_url(format!("http://{addr}/bad_json"));
        let bad_json_res = bad_json_client.fetch_uk_schedule().await;
        assert!(bad_json_res.is_err());

        handle.abort();
    }
}
