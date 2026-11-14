use serde::{Deserialize, Serialize};

/// Status of show episodes synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeSyncStatus {
    Pending,
    Completed,
    Unavailable,
}

impl EpisodeSyncStatus {
    /// Database representation of this status.
    pub const fn as_db_value(self) -> i64 {
        match self {
            EpisodeSyncStatus::Pending => 0,
            EpisodeSyncStatus::Completed => 1,
            EpisodeSyncStatus::Unavailable => 2,
        }
    }

    /// Convert from database integer representation.
    pub const fn from_db_value(val: i64) -> Self {
        match val {
            1 => EpisodeSyncStatus::Completed,
            2 => EpisodeSyncStatus::Unavailable,
            _ => EpisodeSyncStatus::Pending,
        }
    }
}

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
}

/// Outcome of prefetching show episodes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EpisodePrefetchOutcome {
    Success { episodes_stored: u32 },
    AlreadyCurrent,
    OfflineQueued,
    Unavailable,
}

/// Outcome of running a batch cycle of episode prefetching.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpisodeBatchOutcome {
    pub shows_processed: usize,
    pub episodes_stored: usize,
    pub skipped: usize,
    pub unavailable: usize,
}
