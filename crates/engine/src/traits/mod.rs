pub use crate::pure::{GroupedProvider, RawProviderVariant};
use async_trait::async_trait;
pub use shared::models::{
    ConfigError, ExternalProviderSource, PrefetchOutcome, SyncOutcome, ValidatorError,
};
use shared::models::{DbStatus, EngineError};
use std::sync::Arc;

/// Core storage engine interface providing database lifecycle and health operations.
#[async_trait]
pub trait StorageEngine: Send + Sync {
    /// Initializes the storage engine, directory structure, database file, and schema migrations.
    async fn initialize(&self) -> Result<(), EngineError>;

    /// Verifies database connectivity and operational health.
    async fn check_health(&self) -> Result<DbStatus, EngineError>;
}

/// Configuration persistence interface for reading and writing app configuration.
#[async_trait]
pub trait ConfigStore: Send + Sync {
    /// Retrieves the stored TMDB API key, returning `Ok(None)` if no key is configured or file doesn't exist.
    async fn get_tmdb_api_key(&self) -> Result<Option<String>, ConfigError>;

    /// Persists the TMDB API key, creating required directories and file if needed.
    async fn set_tmdb_api_key(&self, key: &str) -> Result<(), ConfigError>;

    /// Retrieves the configured region code, defaulting to "GB" if unconfigured.
    async fn get_region(&self) -> Result<String, ConfigError> {
        Ok("GB".to_string())
    }

    /// Sets the configured region code in the configuration store.
    async fn set_region(&self, _region: &str) -> Result<(), ConfigError> {
        Ok(())
    }

    /// Retrieves the configured prefetch concurrency level from configuration, if set.
    async fn get_prefetch_concurrency(&self) -> Result<Option<usize>, ConfigError> {
        Ok(None)
    }

    /// Sets the prefetch concurrency level in the configuration store.
    async fn set_prefetch_concurrency(&self, _concurrency: usize) -> Result<(), ConfigError> {
        Ok(())
    }
}

/// TMDB API key validation interface.
#[async_trait]
pub trait TmdbValidator: Send + Sync {
    /// Validates an API key against the TMDB API.
    /// Returns `Ok(true)` if valid, `Ok(false)` if invalid/unauthorized, or `Err(ValidatorError)` on network/server failure.
    async fn validate_key(&self, key: &str) -> Result<bool, ValidatorError>;
}

/// Subscription persistence interface for managing provider subscriptions.
#[async_trait]
pub trait SubscriptionStore: Send + Sync {
    /// Retrieves all available providers for the specified region along with their user subscription state.
    async fn get_all_providers(
        &self,
        region: &str,
    ) -> Result<Vec<shared::models::ProviderInfo>, EngineError>;

    /// Atomically updates enabled provider subscriptions. Rejects unknown provider IDs.
    async fn update_subscriptions(&self, enabled_ids: &[String]) -> Result<(), EngineError>;

    /// Checks whether a specific provider is currently enabled.
    async fn is_provider_enabled(&self, provider_id: &str) -> Result<bool, EngineError>;

    /// Upserts a provider mapped to an external ID and region.
    /// If the (source, external_id) exists, updates the name and icon_slug and ensures region junction exists.
    /// If not, generates a new v4 UUID, sets provider_type to 'dynamic' and is_enabled to false,
    /// links to the region, and creates the external ID mapping.
    async fn upsert_provider_with_external_id(
        &self,
        source: ExternalProviderSource,
        external_id: &str,
        name: &str,
        icon_slug: Option<&str>,
        region: &str,
    ) -> Result<shared::models::ProviderInfo, EngineError>;

    /// Finds a provider's internal ID using its external ID from a specific source.
    async fn find_provider_by_external_id(
        &self,
        source: ExternalProviderSource,
        external_id: &str,
    ) -> Result<Option<String>, EngineError>;

    /// Caches a TVMaze network mapping to a provider ID.
    async fn cache_tvmaze_mapping(
        &self,
        provider_id: &str,
        network_id: &str,
    ) -> Result<(), EngineError>;

    /// Upserts a slice of grouped provider families, preserving raw upstream variants in
    /// `provider_external_ids` with their raw names and display priorities, and upserting
    /// canonical provider rows in `all_providers` with aggregated display priority.
    async fn upsert_grouped_providers(
        &self,
        providers: &[crate::pure::GroupedProvider],
        region: &str,
    ) -> Result<usize, EngineError>;
}

/// Schedule persistence interface for reading and storing schedule items.
#[async_trait]
pub trait ScheduleStore: Send + Sync {
    /// Retrieves schedule drops filtered by user enabled subscriptions and sorted with Free-to-Air first.
    async fn get_filtered_schedule(&self)
        -> Result<Vec<shared::models::ScheduleItem>, EngineError>;

    /// Inserts or replaces a batch of schedule items.
    async fn insert_schedule_items(
        &self,
        items: &[shared::models::ScheduleItem],
    ) -> Result<(), EngineError>;
}

/// Schedule aggregation provider interface for fetching external schedule data.
#[async_trait]
pub trait ScheduleProvider: Send + Sync {
    /// Fetches broadcast and streaming listings for `region`.
    /// Networks not present in `providers` or the external ID mappings are registered dynamically
    /// through `subscription_store`, so no listing is dropped for an unknown origin.
    async fn fetch_schedule(
        &self,
        region: &str,
        providers: &[shared::models::ProviderInfo],
        subscription_store: &dyn SubscriptionStore,
    ) -> Result<Vec<shared::models::ScheduleItem>, EngineError>;
}

/// Metadata provider interface for fetching streaming release schedules.
#[async_trait]
pub trait MetadataProvider: Send + Sync {
    /// Fetches UK streaming release schedules from external provider for specified active UK provider IDs.
    async fn fetch_streaming_schedule(
        &self,
        api_key: &str,
        providers: &[String],
    ) -> Result<Vec<shared::models::ScheduleItem>, EngineError>;

    /// Fetches the watch providers available in `region` from the external provider.
    async fn fetch_available_providers(
        &self,
        _api_key: &str,
        _region: &str,
    ) -> Result<Vec<crate::shell::TmdbWatchProvider>, EngineError> {
        Ok(Vec::new())
    }
}

/// Catalog persistence interface for searching TV shows and tracking catalog synchronization.
#[async_trait]
pub trait CatalogStore: Send + Sync {
    /// Searches for shows matching the query via FTS5 index.
    async fn search_shows(
        &self,
        query: &str,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError>;

    /// Upserts a batch of shows and refreshes the FTS5 index.
    async fn upsert_shows(
        &self,
        shows: &[shared::models::ShowSearchResult],
    ) -> Result<(), EngineError>;

    /// Returns catalog statistics including total show count and last sync timestamp.
    async fn get_catalog_stats(&self) -> Result<shared::models::CatalogStats, EngineError>;

    /// Retrieves synchronization metadata for the catalog store.
    async fn get_sync_metadata(
        &self,
    ) -> Result<Option<shared::models::CatalogSyncMetadata>, EngineError>;

    /// Updates synchronization metadata after a sync run.
    async fn set_sync_metadata(
        &self,
        metadata: &shared::models::CatalogSyncMetadata,
    ) -> Result<(), EngineError>;

    /// Returns unhydrated popular show IDs up to the specified limit.
    async fn get_unhydrated_popular_shows(&self, limit: usize) -> Result<Vec<String>, EngineError>;

    /// Returns unhydrated popular shows with their existing metadata up to the specified limit.
    async fn get_unhydrated_shows_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        let ids = self.get_unhydrated_popular_shows(limit).await?;
        let mut shows = Vec::with_capacity(ids.len());
        for id in &ids {
            if let Some(show) = self.get_show_by_id(id).await? {
                shows.push(show);
            }
        }
        Ok(shows)
    }

    /// Returns shows needing metadata enrichment (where overview is null) up to the limit.
    async fn get_shows_needing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        self.get_unhydrated_shows_metadata(limit).await
    }

    /// Returns shows missing metadata (where metadata_status = 0) up to the limit.
    async fn get_shows_missing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        self.get_shows_needing_metadata(limit).await
    }

    /// Returns shows needing full catalog hydration (missing metadata or missing episodes) up to the limit.
    async fn get_shows_needing_hydration(
        &self,
        limit: usize,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        self.get_shows_missing_metadata(limit).await
    }

    /// Returns shows with remote poster URLs needing local caching up to the limit.
    async fn get_shows_needing_image_cache(
        &self,
        _limit: usize,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        Ok(Vec::new())
    }

    /// Returns shows needing artwork caching (poster and/or backdrop) up to the limit.
    async fn get_shows_needing_artwork_cache(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowArtworkTarget>, EngineError> {
        let shows = self.get_shows_needing_image_cache(limit).await?;
        Ok(shows
            .into_iter()
            .map(|s| ShowArtworkTarget {
                id: s.id,
                poster_url: s.poster_url,
                poster_status: 0,
                backdrop_url: None,
                backdrop_status: 2,
            })
            .collect())
    }

    /// Marks a show's backdrop as cached (backdrop_status = 1).
    async fn mark_backdrop_cached(&self, _show_id: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Marks a show's backdrop as unavailable (backdrop_status = 2).
    async fn mark_backdrop_unavailable(&self, _show_id: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Updates show metadata (poster_url, release_year, overview, imdb_id, tvdb_id) in the catalog store.
    async fn update_show_metadata(
        &self,
        id: &str,
        poster_url: Option<&str>,
        release_year: Option<u32>,
        overview: Option<&str>,
        imdb_id: Option<&str>,
        tvdb_id: Option<&str>,
    ) -> Result<(), EngineError>;

    /// Updates show metadata in batches. Defaults to updating each item sequentially.
    async fn update_shows_metadata_batch(
        &self,
        updates: &[ShowMetadataUpdate],
    ) -> Result<(), EngineError> {
        for update in updates {
            self.update_show_metadata(
                &update.id,
                update.poster_url.as_deref(),
                update.release_year,
                update.overview.as_deref(),
                update.imdb_id.as_deref(),
                update.tvdb_id.as_deref(),
            )
            .await?;
        }
        Ok(())
    }

    /// Retrieves a single show by its unique identifier, if present.
    async fn get_show_by_id(
        &self,
        id: &str,
    ) -> Result<Option<shared::models::ShowSearchResult>, EngineError>;

    /// Finds a show's local TMDB ID using its IMDb ID.
    async fn get_show_id_by_imdb(&self, _imdb_id: &str) -> Result<Option<String>, EngineError> {
        Ok(None)
    }

    /// Returns the raw remote poster URL for a show if known.
    async fn get_raw_poster_url(&self, id: &str) -> Result<Option<String>, EngineError> {
        let show = self.get_show_by_id(id).await?;
        Ok(show.and_then(|s| s.poster_url))
    }

    /// Returns the raw remote backdrop URL for a show if known.
    async fn get_raw_backdrop_url(&self, _id: &str) -> Result<Option<String>, EngineError> {
        Ok(None)
    }

    /// Returns a mapping of existing show identifiers to titles.
    async fn get_existing_show_titles(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, EngineError> {
        Ok(std::collections::HashMap::new())
    }

    /// Marks the specified show identifiers as having their posters locally cached.
    async fn mark_posters_cached(&self, _ids: &[String]) -> Result<(), EngineError> {
        Ok(())
    }

    /// Marks the specified show identifiers as needing their posters locally cached (poster_status = 0).
    async fn mark_posters_uncached(&self, _ids: &[String]) -> Result<(), EngineError> {
        Ok(())
    }
}

/// Status of show synchronization for worker pacing and resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowSyncStatus {
    /// Not yet processed or using remote fallback (0). Candidate for worker queries.
    Pending,
    /// Processed successfully (1). Metadata populated or image saved to disk.
    Completed,
    /// Terminal state (2). Content missing upstream / no poster available. Never retried.
    Unavailable,
}

impl ShowSyncStatus {
    /// Database representation of this status.
    pub const fn as_db_value(self) -> i64 {
        match self {
            ShowSyncStatus::Pending => 0,
            ShowSyncStatus::Completed => 1,
            ShowSyncStatus::Unavailable => 2,
        }
    }

    /// Convert from database integer representation.
    pub const fn from_db_value(val: i64) -> Self {
        match val {
            1 => ShowSyncStatus::Completed,
            2 => ShowSyncStatus::Unavailable,
            _ => ShowSyncStatus::Pending,
        }
    }
}

/// Poster resolution state persisted in `shows.poster_status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PosterStatus {
    /// Poster is only available at the remote TMDB URL.
    Remote,
    /// Poster file is cached locally.
    Cached,
    /// No poster exists for this show.
    Unavailable,
}

impl PosterStatus {
    /// Database representation of this status.
    pub const fn as_db_value(self) -> i64 {
        match self {
            PosterStatus::Remote => 0,
            PosterStatus::Cached => 1,
            PosterStatus::Unavailable => 2,
        }
    }

    /// Convert from database integer representation.
    pub const fn from_db_value(val: i64) -> Self {
        match val {
            1 => PosterStatus::Cached,
            2 => PosterStatus::Unavailable,
            _ => PosterStatus::Remote,
        }
    }
}

impl From<PosterStatus> for ShowSyncStatus {
    fn from(status: PosterStatus) -> Self {
        match status {
            PosterStatus::Remote => ShowSyncStatus::Pending,
            PosterStatus::Cached => ShowSyncStatus::Completed,
            PosterStatus::Unavailable => ShowSyncStatus::Unavailable,
        }
    }
}

impl From<ShowSyncStatus> for PosterStatus {
    fn from(status: ShowSyncStatus) -> Self {
        match status {
            ShowSyncStatus::Pending => PosterStatus::Remote,
            ShowSyncStatus::Completed => PosterStatus::Cached,
            ShowSyncStatus::Unavailable => PosterStatus::Unavailable,
        }
    }
}

impl From<shared::models::EpisodeSyncStatus> for ShowSyncStatus {
    fn from(status: shared::models::EpisodeSyncStatus) -> Self {
        match status {
            shared::models::EpisodeSyncStatus::Pending => ShowSyncStatus::Pending,
            shared::models::EpisodeSyncStatus::Completed => ShowSyncStatus::Completed,
            shared::models::EpisodeSyncStatus::Unavailable => ShowSyncStatus::Unavailable,
        }
    }
}

impl From<ShowSyncStatus> for shared::models::EpisodeSyncStatus {
    fn from(status: ShowSyncStatus) -> Self {
        match status {
            ShowSyncStatus::Pending => shared::models::EpisodeSyncStatus::Pending,
            ShowSyncStatus::Completed => shared::models::EpisodeSyncStatus::Completed,
            ShowSyncStatus::Unavailable => shared::models::EpisodeSyncStatus::Unavailable,
        }
    }
}

/// Metadata update payload for a single show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShowMetadataUpdate {
    pub id: String,
    pub poster_url: Option<String>,
    pub release_year: Option<u32>,
    pub overview: Option<String>,
    pub poster_status: Option<PosterStatus>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<String>,
    pub metadata_status: Option<ShowSyncStatus>,
}

/// Target show for artwork caching (poster and/or backdrop).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShowArtworkTarget {
    pub id: String,
    pub poster_url: Option<String>,
    pub poster_status: i64,
    pub backdrop_url: Option<String>,
    pub backdrop_status: i64,
}

/// TMDB catalog seeder interface for background synchronization of TMDB cumulative snapshots.
#[async_trait]
pub trait TmdbSeeder: Send + Sync {
    /// Synchronizes the local catalog store with the latest TMDB cumulative snapshot.
    /// If `force` is false, skips downloading if the last successful sync was within 24 hours.
    async fn sync_catalog(
        &self,
        store: &dyn CatalogStore,
        force: bool,
    ) -> Result<shared::models::SyncOutcome, EngineError>;

    /// Indicates whether a catalog synchronization is actively executing.
    fn is_syncing(&self) -> bool {
        false
    }
}

/// Interface for persistent local disk image store for show posters.
#[async_trait]
pub trait ImageCacheStore: Send + Sync {
    /// Retrieves cached poster image bytes from local disk, returning `Ok(None)` if not found.
    async fn get_poster_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError>;

    /// Persists poster image bytes to local disk cache, returning the local URL path.
    async fn save_poster_bytes(&self, filename: &str, data: &[u8]) -> Result<String, EngineError>;

    /// Checks if a poster image is already cached on local disk.
    async fn has_poster(&self, filename: &str) -> Result<bool, EngineError>;

    /// Retrieves cached backdrop image bytes from local disk, returning `Ok(None)` if not found.
    async fn get_backdrop_bytes(&self, _filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        Ok(None)
    }

    /// Persists backdrop image bytes to local disk cache, returning the local URL path.
    async fn save_backdrop_bytes(
        &self,
        _filename: &str,
        _data: &[u8],
    ) -> Result<String, EngineError> {
        Ok(String::new())
    }

    /// Checks if a backdrop image is already cached on local disk.
    async fn has_backdrop(&self, _filename: &str) -> Result<bool, EngineError> {
        Ok(false)
    }
}

/// TMDB prefetch worker interface for background catalog enrichment and poster prefetching.
#[async_trait]
pub trait CatalogEnricher: Send + Sync {
    /// Prefetches metadata only (overview, release year, poster URL) without downloading image bytes.
    async fn prefetch_metadata(
        &self,
        _store: &dyn CatalogStore,
        _limit: usize,
    ) -> Result<shared::models::PrefetchOutcome, EngineError> {
        Ok(shared::models::PrefetchOutcome::default())
    }

    /// Caches remote poster images to local disk for shows that have remote poster URLs.
    async fn cache_remote_images(
        &self,
        _store: &dyn CatalogStore,
        _image_store: &dyn ImageCacheStore,
        _limit: usize,
    ) -> Result<shared::models::PrefetchOutcome, EngineError> {
        Ok(shared::models::PrefetchOutcome::default())
    }

    /// Enriches search query results with artwork from remote CDN/API if unhydrated.
    async fn enrich_query(
        &self,
        query: &str,
        store: Arc<dyn CatalogStore>,
        image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError>;
}

/// TMDB changes delta client interface for discovering show IDs modified within a date window.
#[async_trait]
pub trait TmdbChangesProvider: Send + Sync {
    /// Queries `/3/tv/changes` with `start_date` and `end_date` parameters across all pages
    /// and returns modified series IDs.
    async fn fetch_changed_show_ids(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<String>, EngineError>;
}

pub mod details;
pub use details::{RichShowHydrator, ShowDetailStore};

pub use crate::tmdb::changes::TmdbChangesClient;
pub use crate::tmdb::details::{
    HydratedShowPayload, RichHydrationOutcome, TmdbRichHydrator, MAX_APPENDED_SEASONS,
};
pub mod watchlist;
pub use watchlist::WatchlistStore;
pub mod dashboard;
pub use dashboard::DashboardStore;
