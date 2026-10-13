use serde::{Deserialize, Serialize};

/// Represents the overall health status of the application.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Ok,
    Degraded,
    Down,
}

/// Represents the status of the storage database.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DbStatus {
    Connected,
    Disconnected,
    Error(String),
}

/// System health API response payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthResponse {
    pub status: HealthStatus,
    pub database: DbStatus,
    pub version: String,
    pub uptime_seconds: u64,
}

/// Engine errors across storage, migrations, and operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("Database error: {0}")]
    DatabaseError(String),
    #[error("Migration error: {0}")]
    MigrationError(String),
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),
    #[error("Entity not found: {0}")]
    NotFound(String),
    #[error("Conflict: {0}")]
    Conflict(String),
}

/// Configuration status API response payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConfigResponse {
    pub is_configured: bool,
}

/// Request payload to set or update the TMDB API key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TmdbKeyRequest {
    pub api_key: String,
}

/// Configuration and persistence errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("I/O error: {0}")]
    IoError(String),
    #[error("Serialization error: {0}")]
    SerializationError(String),
    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),
}

/// TMDB API Key validation errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidatorError {
    #[error("TMDB validation timed out")]
    Timeout,
    #[error("Network error during TMDB validation: {0}")]
    Network(String),
    #[error("TMDB API error ({status}): {message}")]
    Api { status: u16, message: String },
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("Invalid response: {0}")]
    InvalidResponse(String),
}

/// Identifies external upstream sources for watch providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExternalProviderSource {
    #[serde(rename = "tmdb")]
    Tmdb,
    #[serde(rename = "tvmaze")]
    TvMaze,
}

impl ExternalProviderSource {
    /// Returns the canonical static string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tmdb => "tmdb",
            Self::TvMaze => "tvmaze",
        }
    }
}

impl std::fmt::Display for ExternalProviderSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for ExternalProviderSource {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "tmdb" => Ok(Self::Tmdb),
            "tvmaze" => Ok(Self::TvMaze),
            other => Err(format!("Unknown external provider source: {other}")),
        }
    }
}

/// Provider subscription information for UK TV networks and streaming services.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub provider_type: String,
    pub is_enabled: bool,
    pub icon_slug: Option<String>,
    #[serde(default = "default_display_priority")]
    pub display_priority: u32,
}

pub fn default_display_priority() -> u32 {
    100
}

/// Returns the canonical display priority (< 50) for primary UK broadcast and streaming services.
pub fn canonical_display_priority(id: &str) -> u32 {
    match id {
        "bbc_iplayer" => 1,
        "itvx" => 2,
        "channel4" => 3,
        "sky_tv" => 4,
        "netflix_uk" => 5,
        "disney_plus_uk" => 6,
        "apple_tv_plus" => 7,
        "prime_video_uk" => 8,
        "now_tv" => 9,
        "paramount_plus" => 10,
        "channel5" | "channel_5" => 11,
        _ => 100,
    }
}

/// Returns true if the given provider ID is an identifier for a curated UK provider.
pub fn is_curated_uk_provider_id(id: &str) -> bool {
    matches!(
        id,
        "bbc_iplayer"
            | "itvx"
            | "channel4"
            | "channel_4"
            | "channel5"
            | "channel_5"
            | "sky_tv"
            | "sky"
            | "netflix_uk"
            | "netflix"
            | "disney_plus_uk"
            | "disney_plus"
            | "apple_tv_plus"
            | "apple_tv"
            | "prime_video_uk"
            | "prime_video"
            | "now_tv"
            | "now"
            | "paramount_plus"
            | "paramount"
    )
}

/// Returns true if the given title corresponds to a curated primary UK service.
pub fn is_curated_uk_title(title: &str) -> bool {
    matches!(
        title,
        "BBC iPlayer"
            | "ITVX"
            | "Channel 4"
            | "Channel 5"
            | "Sky TV"
            | "Netflix UK"
            | "Disney+ UK"
            | "Apple TV+"
            | "Prime Video UK"
            | "NOW"
            | "Paramount+"
    )
}

impl ProviderInfo {
    /// Returns true if this provider is a curated primary UK provider.
    pub fn is_curated_uk(&self) -> bool {
        is_curated_uk_provider_id(&self.id) || is_curated_uk_title(&self.clean_title())
    }

    /// Returns true if this provider is a channel suffix or flavour duplicate.
    pub fn is_flavour_or_channel_variant(&self) -> bool {
        if is_curated_uk_provider_id(&self.id) {
            return false;
        }
        let lower = self.name.to_lowercase();
        const SUFFIXES: &[&str] = &[
            " amazon channel",
            " apple tv channel",
            " on prime video",
            " roku channel",
            " on apple tv",
            " on amazon",
            " standard with ads",
            " basic with ads",
            " free with ads",
            " (free with ads)",
            " (with ads)",
            " ad-supported",
            " with ads",
        ];
        SUFFIXES.iter().any(|s| lower.ends_with(s))
            || self.id.ends_with("_amazon_channel")
            || self.id.ends_with("_apple_channel")
            || self.id.ends_with("_roku_channel")
    }

    /// Returns the cleaned display title for this provider (e.g. "Paramount Plus" -> "Paramount+").
    pub fn clean_title(&self) -> String {
        let name = self.name.trim();
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "paramount plus" | "paramount+" | "paramount" => return "Paramount+".to_string(),
            "bbc iplayer" | "bbc iplayer hd" => return "BBC iPlayer".to_string(),
            "itvx" | "itv hub" => return "ITVX".to_string(),
            "channel 4" | "channel4" | "all 4" | "all4" => return "Channel 4".to_string(),
            "channel 5" | "channel5" | "my5" | "my 5" => return "Channel 5".to_string(),
            "sky tv" | "sky go" | "sky" => return "Sky TV".to_string(),
            "now" | "now tv" => return "NOW".to_string(),
            "netflix" | "netflix uk" => return "Netflix UK".to_string(),
            "disney+" | "disney plus" | "disney+ uk" => return "Disney+ UK".to_string(),
            "apple tv+" | "apple tv plus" | "apple tv" => return "Apple TV+".to_string(),
            "amazon prime video" | "prime video" | "prime video uk" | "amazon prime" => {
                return "Prime Video UK".to_string();
            }
            _ => {}
        }

        match self.id.as_str() {
            "paramount_plus" | "paramount" => return "Paramount+".to_string(),
            "bbc_iplayer" => return "BBC iPlayer".to_string(),
            "itvx" => return "ITVX".to_string(),
            "channel4" | "channel_4" => return "Channel 4".to_string(),
            "channel5" | "channel_5" => return "Channel 5".to_string(),
            "sky_tv" | "sky" => return "Sky TV".to_string(),
            "now_tv" | "now" => return "NOW".to_string(),
            "netflix_uk" | "netflix" => return "Netflix UK".to_string(),
            "disney_plus_uk" | "disney_plus" => return "Disney+ UK".to_string(),
            "apple_tv_plus" | "apple_tv" => return "Apple TV+".to_string(),
            "prime_video_uk" | "prime_video" => return "Prime Video UK".to_string(),
            _ => {}
        }

        const AD_SUFFIXES: &[&str] = &[
            " standard with ads",
            " basic with ads",
            " free with ads",
            " (free with ads)",
            " (with ads)",
            " ad-supported",
            " with ads",
        ];
        for suffix in AD_SUFFIXES {
            if lower.ends_with(suffix) {
                let stripped = lower[..lower.len() - suffix.len()].trim();
                match stripped {
                    "paramount plus" | "paramount+" | "paramount" => {
                        return "Paramount+".to_string()
                    }
                    "bbc iplayer" | "bbc iplayer hd" => return "BBC iPlayer".to_string(),
                    "itvx" | "itv hub" => return "ITVX".to_string(),
                    "channel 4" | "channel4" | "all 4" | "all4" => return "Channel 4".to_string(),
                    "channel 5" | "channel5" | "my5" | "my 5" => return "Channel 5".to_string(),
                    "sky tv" | "sky go" | "sky" => return "Sky TV".to_string(),
                    "now" | "now tv" => return "NOW".to_string(),
                    "netflix" | "netflix uk" => return "Netflix UK".to_string(),
                    "disney+" | "disney plus" | "disney+ uk" => return "Disney+ UK".to_string(),
                    "apple tv+" | "apple tv plus" | "apple tv" => return "Apple TV+".to_string(),
                    "amazon prime video" | "prime video" | "prime video uk" | "amazon prime" => {
                        return "Prime Video UK".to_string();
                    }
                    _ => {}
                }
            }
        }

        name.to_string()
    }

    /// Returns true if this provider is a canonical UK provider (< 50 priority and no channel clutter).
    pub fn is_canonical(&self) -> bool {
        !self.is_flavour_or_channel_variant()
            && (self.is_curated_uk() || self.display_priority < 50)
    }
}

/// Request payload to update enabled provider subscriptions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubscriptionUpdateRequest {
    pub enabled_provider_ids: Vec<String>,
}

/// Schedule item representing a UK TV broadcast or streaming drop.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScheduleItem {
    pub id: String,
    pub show_title: String,
    pub episode_title: String,
    pub season_number: u32,
    pub episode_number: u32,
    pub air_date: String,
    pub air_time: String,
    pub provider_id: String,
    pub provider_name: String,
    pub is_free_to_air: bool,
    pub deep_link: Option<String>,
    pub poster_url: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub network_name: Option<String>,
    #[serde(default)]
    pub show_id: Option<String>,
}

impl ScheduleItem {
    /// Returns the non-empty linear broadcast channel name if available.
    pub fn channel_name(&self) -> Option<&str> {
        self.network_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    }

    /// Returns the primary badge display label: exact linear broadcast channel if present,
    /// or streaming provider name as fallback.
    pub fn display_badge_name(&self) -> &str {
        self.channel_name().unwrap_or(&self.provider_name)
    }

    /// Returns whether this schedule item represents a linear broadcast channel drop.
    pub fn is_linear_channel(&self) -> bool {
        self.channel_name().is_some()
    }
}

/// Search result for a TV show from the local FTS5 catalog.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ShowSearchResult {
    pub id: String,
    pub title: String,
    pub release_year: Option<u32>,
    pub overview: Option<String>,
    pub poster_url: Option<String>,
    pub provider_ids: Vec<String>,
    #[serde(default)]
    pub popularity: Option<f64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub tvdb_id: Option<String>,
}

/// Statistics about the local show catalog.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogStats {
    pub total_shows: u64,
    #[serde(default)]
    pub detailed_shows: u64,
    pub last_synced_at: Option<String>,
    #[serde(default)]
    pub cached_images: u64,
    #[serde(default)]
    pub total_images: u64,
}

/// Outcome of a catalog synchronization run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncOutcome {
    Success,
    PartialFailure(String),
    Failed(String),
}

/// Synchronization metadata for the catalog store.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogSyncMetadata {
    pub last_synced_at: String,
    pub outcome: SyncOutcome,
    pub total_synced: u64,
}

/// Combined catalog status response payload.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogStatusResponse {
    pub total_shows: u64,
    pub last_synced_at: Option<String>,
    pub sync_metadata: Option<CatalogSyncMetadata>,
    pub stats: CatalogStats,
    #[serde(default)]
    pub is_syncing: bool,
}

/// Response payload for catalog sync request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncResponse {
    pub status: String,
    pub outcome: SyncOutcome,
}

/// Outcome of prefetching metadata and poster image bytes.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrefetchOutcome {
    pub shows_enriched: usize,
    pub skipped: usize,
    pub is_throttled: bool,
}

/// Status of show episodes synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeSyncStatus {
    Pending,
    InProgress,
    Completed,
    Unavailable,
}

impl EpisodeSyncStatus {
    /// Database representation of this status.
    pub const fn as_db_value(self) -> i64 {
        match self {
            EpisodeSyncStatus::Pending => 0,
            EpisodeSyncStatus::InProgress => 1,
            EpisodeSyncStatus::Completed => 2,
            EpisodeSyncStatus::Unavailable => 3,
        }
    }

    /// Convert from database integer representation.
    pub const fn from_db_value(val: i64) -> Self {
        match val {
            1 => EpisodeSyncStatus::InProgress,
            2 => EpisodeSyncStatus::Completed,
            3 => EpisodeSyncStatus::Unavailable,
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
    pub progress: ShowProgress,
    pub in_watchlist: bool,
}

/// Season summary record for storage and UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeasonSummary {
    pub season_number: u32,
    pub episode_count: u32,
    pub name: String,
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
}

/// Record of an episode watched by the user.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchedEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    pub watched_at: u64,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schedule_item_linear_channel_present() {
        let item = ScheduleItem {
            network_name: Some("BBC One".into()),
            provider_name: "BBC iPlayer".into(),
            ..Default::default()
        };
        assert_eq!(item.channel_name(), Some("BBC One"));
        assert_eq!(item.display_badge_name(), "BBC One");
        assert!(item.is_linear_channel());
    }

    #[test]
    fn test_schedule_item_linear_channel_none_falls_back_to_provider() {
        let item = ScheduleItem {
            network_name: None,
            provider_name: "Netflix".into(),
            ..Default::default()
        };
        assert_eq!(item.channel_name(), None);
        assert_eq!(item.display_badge_name(), "Netflix");
        assert!(!item.is_linear_channel());
    }

    #[test]
    fn test_schedule_item_linear_channel_empty_or_whitespace_falls_back() {
        let empty = ScheduleItem {
            network_name: Some("".into()),
            provider_name: "Prime Video".into(),
            ..Default::default()
        };
        assert_eq!(empty.channel_name(), None);
        assert_eq!(empty.display_badge_name(), "Prime Video");
        assert!(!empty.is_linear_channel());

        let whitespace = ScheduleItem {
            network_name: Some("   \t\n ".into()),
            provider_name: "Apple TV+".into(),
            ..Default::default()
        };
        assert_eq!(whitespace.channel_name(), None);
        assert_eq!(whitespace.display_badge_name(), "Apple TV+");
        assert!(!whitespace.is_linear_channel());
    }
}
