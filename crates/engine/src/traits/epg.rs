use async_trait::async_trait;
use shared::models::{EngineError, ScheduleItem};

use crate::pure::xmltv::{EpgSyncMetadata, XmltvProgramme};

/// Persistence interface for UK XMLTV EPG programmes and sync metadata.
#[async_trait]
pub trait EpgStore: Send + Sync {
    /// Atomically replaces cached EPG programmes from the latest feed sync and updates sync metadata.
    async fn replace_epg_programmes(
        &self,
        source_url: &str,
        programmes: &[XmltvProgramme],
        synced_at: &str,
    ) -> Result<usize, EngineError>;

    /// Returns the most recent EPG sync metadata, if any.
    async fn get_epg_sync_metadata(&self) -> Result<Option<EpgSyncMetadata>, EngineError>;

    /// Returns active/upcoming EPG programmes from `min_uk_date` onward.
    async fn get_active_epg_programmes(
        &self,
        min_uk_date: &str,
    ) -> Result<Vec<XmltvProgramme>, EngineError>;

    /// Returns enabled-subscription EPG programmes mapped to `ScheduleItem`s for the Schedule view.
    async fn get_epg_schedule_items(&self) -> Result<Vec<ScheduleItem>, EngineError>;

    /// Removes EPG programmes whose `uk_air_date` is strictly before `cutoff_uk_date`.
    async fn prune_expired_epg_programmes(
        &self,
        cutoff_uk_date: &str,
    ) -> Result<u64, EngineError>;
}

/// Persistence interface for 24h-cached TMDB `/tv/{id}/watch/providers`.
#[async_trait]
pub trait WatchProviderCacheStore: Send + Sync {
    /// Upserts a watch-provider cache entry (`season_number = -1` for series-level).
    async fn upsert_watch_provider_cache(
        &self,
        show_id: &str,
        season_number: i32,
        region: &str,
        provider_ids: &[String],
        raw_provider_names: &[String],
        fetched_at: &str,
    ) -> Result<(), EngineError>;

    /// Returns cached `(provider_ids, raw_provider_names)` if fetched within `max_age_secs`.
    async fn get_fresh_watch_provider_cache(
        &self,
        show_id: &str,
        season_number: i32,
        region: &str,
        max_age_secs: u64,
    ) -> Result<Option<(Vec<String>, Vec<String>)>, EngineError>;
}
