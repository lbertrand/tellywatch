use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use shared::models::{EngineError, ScheduleItem};
use std::time::Duration;

use crate::traits::MetadataProvider;

pub const DEFAULT_TMDB_BASE_URL: &str = "https://api.themoviedb.org";
pub const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Provider model for TMDB watch provider response.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TmdbWatchProvider {
    pub provider_id: u32,
    pub provider_name: String,
    #[serde(default)]
    pub logo_path: Option<String>,
    #[serde(default)]
    pub display_priority: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct TmdbWatchProvidersResponse {
    results: Vec<TmdbWatchProvider>,
}

/// Production TMDB schedule adapter implementing `MetadataProvider`.
#[derive(Debug, Clone)]
pub struct TmdbScheduleAdapter {
    client: reqwest::Client,
    base_url: String,
    region: String,
}

impl Default for TmdbScheduleAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl TmdbScheduleAdapter {
    /// Creates a new `TmdbScheduleAdapter` with default settings.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TMDB_BASE_URL.to_string(),
            region: "GB".to_string(),
        }
    }

    /// Sets a custom base URL.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets the target watch region.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = region.into();
        self
    }

    /// Returns the target watch region.
    pub fn region(&self) -> &str {
        &self.region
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

    /// Fetches available watch providers from TMDB `/3/watch/providers/tv` for the specified region.
    pub async fn fetch_watch_providers(
        &self,
        api_key: &str,
        region: &str,
    ) -> Result<Vec<TmdbWatchProvider>, EngineError> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "TMDB API key is empty or missing (HTTP 401)".to_string(),
            ));
        }

        let url = format!(
            "{}/3/watch/providers/tv",
            self.base_url.trim_end_matches('/')
        );

        let mut req = self
            .client
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/json")
            .query(&[("watch_region", region)]);

        if trimmed_key.starts_with("eyJ") {
            req = req.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {trimmed_key}"),
            );
        } else {
            req = req.query(&[("api_key", trimmed_key)]);
        }

        let resp = req.send().await.map_err(|err| {
            EngineError::ConnectionFailed(format!("TMDB network request failed: {err}"))
        })?;

        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(EngineError::ConnectionFailed(
                "TMDB request unauthorized (HTTP 401)".to_string(),
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(EngineError::ConnectionFailed(
                "TMDB request rate limited (HTTP 429)".to_string(),
            ));
        }
        if !status.is_success() {
            return Err(EngineError::ConnectionFailed(format!(
                "TMDB request failed with status HTTP {status}"
            )));
        }

        let body: TmdbWatchProvidersResponse = resp.json().await.map_err(|err| {
            EngineError::DatabaseError(format!("Failed to parse TMDB watch providers JSON: {err}"))
        })?;

        Ok(body.results)
    }
}

/// Maps canonical UK provider identifier to TMDB UK watch provider ID.
pub fn map_provider_to_tmdb_id(provider_id: &str) -> Option<u32> {
    match provider_id {
        "apple_tv_plus" => Some(2),
        "netflix_uk" => Some(8),
        "prime_video_uk" => Some(9),
        "sky_tv" => Some(29),
        "bbc_iplayer" => Some(38),
        "now_tv" => Some(39),
        "itvx" => Some(41),
        "channel4" => Some(103),
        "disney_plus_uk" => Some(337),
        "paramount_plus" => Some(531),
        _ => None,
    }
}

/// Maps TMDB UK watch provider ID to canonical provider tuple:
/// `(provider_id, provider_name, is_free_to_air)`
pub fn map_tmdb_id_to_provider(tmdb_id: u32) -> Option<(&'static str, &'static str, bool)> {
    match tmdb_id {
        2 => Some(("apple_tv_plus", "Apple TV+", false)),
        8 => Some(("netflix_uk", "Netflix UK", false)),
        9 => Some(("prime_video_uk", "Prime Video UK", false)),
        29 => Some(("sky_tv", "Sky TV", false)),
        38 => Some(("bbc_iplayer", "BBC iPlayer", true)),
        39 => Some(("now_tv", "NOW", false)),
        41 => Some(("itvx", "ITVX", true)),
        103 => Some(("channel4", "Channel 4", true)),
        337 => Some(("disney_plus_uk", "Disney+ UK", false)),
        531 => Some(("paramount_plus", "Paramount+", false)),
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
struct TmdbDiscoverResponse {
    #[allow(dead_code)]
    pub page: Option<u32>,
    pub results: Vec<TmdbDiscoverShow>,
}

#[derive(Debug, Deserialize)]
struct TmdbDiscoverShow {
    pub id: i64,
    pub name: Option<String>,
    pub first_air_date: Option<String>,
    pub poster_path: Option<String>,
    pub overview: Option<String>,
}

#[async_trait]
impl MetadataProvider for TmdbScheduleAdapter {
    async fn fetch_streaming_schedule(
        &self,
        api_key: &str,
        providers: &[String],
    ) -> Result<Vec<ScheduleItem>, EngineError> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "TMDB API key is empty or missing (HTTP 401)".to_string(),
            ));
        }

        let mut items = Vec::new();

        for provider_id in providers {
            let Some(tmdb_provider_id) = map_provider_to_tmdb_id(provider_id) else {
                continue;
            };

            let provider_info = map_tmdb_id_to_provider(tmdb_provider_id);
            let (canon_id, canon_name, is_free_to_air) =
                provider_info.unwrap_or((provider_id.as_str(), provider_id.as_str(), false));

            let url = format!("{}/3/discover/tv", self.base_url.trim_end_matches('/'));

            let mut req = self
                .client
                .get(&url)
                .header(reqwest::header::ACCEPT, "application/json")
                .query(&[
                    ("watch_region", self.region.as_str()),
                    ("with_watch_providers", &tmdb_provider_id.to_string()),
                ]);

            if trimmed_key.starts_with("eyJ") {
                req = req.header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {trimmed_key}"),
                );
            } else {
                req = req.query(&[("api_key", trimmed_key)]);
            }

            let resp = req.send().await.map_err(|err| {
                EngineError::ConnectionFailed(format!("TMDB network request failed: {err}"))
            })?;

            let status = resp.status();
            if status == reqwest::StatusCode::UNAUTHORIZED {
                return Err(EngineError::ConnectionFailed(
                    "TMDB request unauthorized (HTTP 401)".to_string(),
                ));
            }
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                return Err(EngineError::ConnectionFailed(
                    "TMDB request rate limited (HTTP 429)".to_string(),
                ));
            }
            if !status.is_success() {
                return Err(EngineError::ConnectionFailed(format!(
                    "TMDB request failed with status HTTP {status}"
                )));
            }

            let discover_body: TmdbDiscoverResponse = resp.json().await.map_err(|err| {
                EngineError::DatabaseError(format!("Failed to parse TMDB discover JSON: {err}"))
            })?;

            for show in discover_body.results {
                let poster_url = show.poster_path.map(|p| {
                    if p.starts_with("http://") || p.starts_with("https://") {
                        p
                    } else {
                        format!("https://image.tmdb.org/t/p/w500{}", p)
                    }
                });

                let deep_link = Some(format!("https://www.themoviedb.org/tv/{}", show.id));

                items.push(ScheduleItem {
                    id: format!("tmdb_{}", show.id),
                    show_title: show.name.unwrap_or_else(|| "Unknown Show".to_string()),
                    episode_title: "Streaming Drop".to_string(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: show.first_air_date.unwrap_or_default(),
                    air_time: "00:00".to_string(),
                    provider_id: canon_id.to_string(),
                    provider_name: canon_name.to_string(),
                    is_free_to_air,
                    deep_link,
                    poster_url,
                    description: show.overview,
                    network_name: None,
                    show_id: Some(show.id.to_string()),
                });
            }
        }

        Ok(items)
    }

    async fn fetch_available_providers(
        &self,
        api_key: &str,
        region: &str,
    ) -> Result<Vec<TmdbWatchProvider>, EngineError> {
        self.fetch_watch_providers(api_key, region).await
    }
}
