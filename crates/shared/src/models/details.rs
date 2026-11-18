use super::availability::ShowAvailability;
use serde::{Deserialize, Serialize};

/// Trailer video metadata for a TV show.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrailerMetadata {
    pub key: String,
    pub site: String,
    pub name: String,
    #[serde(default)]
    pub official: bool,
}

/// Streaming provider deep link and brand metadata for UK watch options.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderDeepLink {
    pub provider_id: String,
    pub provider_name: String,
    #[serde(default)]
    pub icon_slug: Option<String>,
    pub url: String,
}

/// Information about the next scheduled episode to air for a returning series.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NextEpisodeAirInfo {
    pub season_number: u32,
    pub episode_number: u32,
    pub name: String,
    pub air_date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_name: Option<String>,
}

/// Rich show detail payload combining local catalog metadata, UK BBFC certification,
/// trailer metadata, provider deep links, and upcoming episode air info.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RichShowDetail {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub release_year: Option<u32>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub backdrop_url: Option<String>,
    #[serde(default)]
    pub tagline: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub bbfc_rating: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub episode_run_time: Option<u32>,
    #[serde(default)]
    pub vote_average: Option<f64>,
    #[serde(default)]
    pub popularity: Option<f64>,
    #[serde(default)]
    pub provider_ids: Vec<String>,
    #[serde(default)]
    pub provider_links: Vec<ProviderDeepLink>,
    #[serde(default)]
    pub trailer: Option<TrailerMetadata>,
    #[serde(default)]
    pub next_episode_to_air: Option<NextEpisodeAirInfo>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub tvdb_id: Option<String>,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub origin_country: Option<String>,
    #[serde(default)]
    pub original_network: Option<String>,
    #[serde(default)]
    pub is_hydrated: bool,
    #[serde(default)]
    pub is_pending_hydration: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub availability: Option<ShowAvailability>,
}
