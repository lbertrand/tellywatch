use serde::{Deserialize, Serialize};

use super::watchlist::WatchlistEntry;
use super::ScheduleItem;

/// Raw schedule drop before series deduplication and aggregation.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RawScheduleDrop {
    pub id: String,
    pub show_id: Option<String>,
    pub show_title: String,
    pub episode_title: String,
    pub season_number: u32,
    pub episode_number: u32,
    pub air_date: String,
    pub air_time: Option<String>,
    pub provider_id: String,
    pub provider_name: String,
    #[serde(default)]
    pub network_name: Option<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub is_free_to_air: bool,
}

impl From<ScheduleItem> for RawScheduleDrop {
    fn from(item: ScheduleItem) -> Self {
        Self {
            id: item.id,
            show_id: item.show_id,
            show_title: item.show_title,
            episode_title: item.episode_title,
            season_number: item.season_number,
            episode_number: item.episode_number,
            air_date: item.air_date,
            air_time: if item.air_time.trim().is_empty() {
                None
            } else {
                Some(item.air_time)
            },
            provider_id: item.provider_id,
            provider_name: item.provider_name,
            network_name: item.network_name,
            poster_url: item.poster_url,
            is_free_to_air: item.is_free_to_air,
        }
    }
}

impl From<&ScheduleItem> for RawScheduleDrop {
    fn from(item: &ScheduleItem) -> Self {
        Self {
            id: item.id.clone(),
            show_id: item.show_id.clone(),
            show_title: item.show_title.clone(),
            episode_title: item.episode_title.clone(),
            season_number: item.season_number,
            episode_number: item.episode_number,
            air_date: item.air_date.clone(),
            air_time: if item.air_time.trim().is_empty() {
                None
            } else {
                Some(item.air_time.clone())
            },
            provider_id: item.provider_id.clone(),
            provider_name: item.provider_name.clone(),
            network_name: item.network_name.clone(),
            poster_url: item.poster_url.clone(),
            is_free_to_air: item.is_free_to_air,
        }
    }
}

/// Deduplicated upcoming drop card representing the earliest upcoming drop for a series.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpcomingDropCard {
    pub show_id: Option<String>,
    pub show_title: String,
    pub episode_title: String,
    pub season_number: u32,
    pub episode_number: u32,
    pub air_date: String,
    pub air_time: Option<String>,
    pub provider_id: String,
    pub provider_name: String,
    #[serde(default)]
    pub network_name: Option<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    pub drop_subtitle: String,
    #[serde(default)]
    pub total_episodes_in_window: usize,
    /// Indicates whether this series is in the user's active watchlist.
    #[serde(default)]
    pub in_watchlist: bool,
    /// General priority flag used for sorting and badge display in UI components.
    #[serde(default)]
    pub is_priority: bool,
    /// Specific priority flag indicating the priority was derived from watchlist cross-referencing.
    #[serde(default)]
    pub watchlist_priority: bool,
}

impl UpcomingDropCard {
    /// Atomically marks the card with watchlist priority status across all priority indicators.
    pub fn mark_watchlist_priority(&mut self) {
        self.in_watchlist = true;
        self.is_priority = true;
        self.watchlist_priority = true;
    }

    /// Returns true if the drop card has any priority indicator set.
    pub fn is_prioritized(&self) -> bool {
        self.is_priority || self.watchlist_priority || self.in_watchlist
    }
}

/// Trending show card for dashboard display.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TrendingShowCard {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub backdrop_url: Option<String>,
    #[serde(default)]
    pub provider_ids: Vec<String>,
    #[serde(default)]
    pub popularity: Option<f64>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub in_watchlist: bool,
}

/// Dashboard data payload combining upcoming drops, trending shows, and continue watching items.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DashboardData {
    pub upcoming_drops: Vec<UpcomingDropCard>,
    #[serde(default)]
    pub premieres: Vec<UpcomingDropCard>,
    pub trending_shows: Vec<TrendingShowCard>,
    #[serde(default)]
    pub continue_watching: Vec<WatchlistEntry>,
    #[serde(default)]
    pub up_next: Vec<WatchlistEntry>,
}
