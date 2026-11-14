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

pub mod catalog;
pub use catalog::{
    CatalogStore, PosterStatus, ShowArtworkTarget, ShowMetadataUpdate, ShowSyncStatus,
};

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

    /// Retrieves cached episode still image bytes from local disk, returning `Ok(None)` if not found.
    async fn get_still_bytes(&self, _filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        Ok(None)
    }

    /// Persists episode still image bytes to local disk cache, returning the local URL path.
    async fn save_still_bytes(&self, _filename: &str, _data: &[u8]) -> Result<String, EngineError> {
        Ok(String::new())
    }

    /// Checks if an episode still image is already cached on local disk.
    async fn has_still(&self, _filename: &str) -> Result<bool, EngineError> {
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
pub mod queue;
pub use queue::*;
