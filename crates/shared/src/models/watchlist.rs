use serde::{Deserialize, Serialize};

use super::availability::{RegionalDate, ShowAvailability};

/// Up next episode details.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpNextEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    pub title: String,
    pub air_date: Option<String>,
}

/// Progress metrics for a show in watchlist.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ShowProgress {
    pub total_episodes: u32,
    pub watched_episodes: u32,
    pub percentage: f32,
    pub up_next: Option<UpNextEpisode>,
    pub is_completed: bool,
}

/// Watchlist entry combining show info and viewing progress.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WatchlistEntry {
    pub show_id: String,
    pub title: String,
    pub poster_url: Option<String>,
    #[serde(default)]
    pub provider_ids: Vec<String>,
    pub progress: ShowProgress,
    pub in_watchlist: bool,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub availability: Option<ShowAvailability>,
}

/// Season summary record for storage and UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeasonSummary {
    pub season_number: u32,
    pub episode_count: u32,
    pub name: String,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
}

/// Detailed episode record stored in local SQLite database.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpisodeRecord {
    pub show_id: String,
    pub season_number: u32,
    pub episode_number: u32,
    pub name: String,
    pub air_date: Option<String>,
    pub overview: Option<String>,
    #[serde(default)]
    pub still_path: Option<String>,
    #[serde(default)]
    pub runtime: Option<u32>,
}

/// Record of an episode watched by the user.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchedEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    pub watched_at: u64,
}

/// Detailed season information including episode details and watch status for UI display.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeasonDetail {
    pub season_number: u32,
    pub episode_count: u32,
    pub name: String,
    pub episodes: Vec<EpisodeDetail>,
}

/// Episode detail with watch status for UI display.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpisodeDetail {
    pub season_number: u32,
    pub episode_number: u32,
    pub name: String,
    pub air_date: Option<String>,
    pub overview: Option<String>,
    pub watched: bool,
    #[serde(default)]
    pub still_path: Option<String>,
    #[serde(default)]
    pub runtime: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regional_date: Option<RegionalDate>,
}
