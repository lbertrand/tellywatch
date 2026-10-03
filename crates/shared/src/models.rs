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
