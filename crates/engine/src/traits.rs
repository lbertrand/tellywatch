use async_trait::async_trait;
pub use shared::models::{ConfigError, SyncOutcome, ValidatorError};
use shared::models::{DbStatus, EngineError};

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
}

/// TMDB API key validation interface.
#[async_trait]
pub trait TmdbValidator: Send + Sync {
    /// Validates an API key against the TMDB API.
    /// Returns `Ok(true)` if valid, `Ok(false)` if invalid/unauthorized, or `Err(ValidatorError)` on network/server failure.
    async fn validate_key(&self, key: &str) -> Result<bool, ValidatorError>;
}

/// Subscription persistence interface for managing UK provider subscriptions.
#[async_trait]
pub trait SubscriptionStore: Send + Sync {
    /// Retrieves all available UK providers along with their user subscription state.
    async fn get_all_providers(&self) -> Result<Vec<shared::models::ProviderInfo>, EngineError>;

    /// Atomically updates enabled provider subscriptions. Rejects unknown provider IDs.
    async fn update_subscriptions(&self, enabled_ids: &[String]) -> Result<(), EngineError>;

    /// Checks whether a specific provider is currently enabled.
    async fn is_provider_enabled(&self, provider_id: &str) -> Result<bool, EngineError>;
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
    /// Fetches UK broadcast and streaming listings.
    async fn fetch_uk_schedule(&self) -> Result<Vec<shared::models::ScheduleItem>, EngineError>;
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
}
