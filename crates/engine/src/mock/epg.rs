use async_trait::async_trait;
use shared::models::{EngineError, ScheduleItem};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::pure::xmltv::{EpgSyncMetadata, XmltvProgramme};
use crate::traits::{EpgStore, WatchProviderCacheStore};

type ProviderCacheMap = HashMap<(String, i32, String), (Vec<String>, Vec<String>, String)>;

/// In-memory mock implementation of `EpgStore` and `WatchProviderCacheStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockEpgStore {
    programmes: Arc<RwLock<Vec<XmltvProgramme>>>,
    metadata: Arc<RwLock<Option<EpgSyncMetadata>>>,
    provider_cache: Arc<RwLock<ProviderCacheMap>>,
}

impl MockEpgStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl EpgStore for MockEpgStore {
    async fn replace_epg_programmes(
        &self,
        source_url: &str,
        programmes: &[XmltvProgramme],
        synced_at: &str,
    ) -> Result<usize, EngineError> {
        *self.programmes.write().await = programmes.to_vec();
        *self.metadata.write().await = Some(EpgSyncMetadata {
            source_url: source_url.to_string(),
            last_synced_at: synced_at.to_string(),
            programme_count: programmes.len() as u64,
        });
        Ok(programmes.len())
    }

    async fn get_epg_sync_metadata(&self) -> Result<Option<EpgSyncMetadata>, EngineError> {
        Ok(self.metadata.read().await.clone())
    }

    async fn get_active_epg_programmes(
        &self,
        min_uk_date: &str,
    ) -> Result<Vec<XmltvProgramme>, EngineError> {
        let guard = self.programmes.read().await;
        Ok(guard
            .iter()
            .filter(|p| p.uk_air_date.as_str() >= min_uk_date)
            .cloned()
            .collect())
    }

    async fn get_epg_schedule_items(&self) -> Result<Vec<ScheduleItem>, EngineError> {
        let guard = self.programmes.read().await;
        Ok(guard
            .iter()
            .map(|p| ScheduleItem {
                id: p.id.clone(),
                show_title: p.title.clone(),
                episode_title: p.sub_title.clone().unwrap_or_else(|| "TBA".to_string()),
                season_number: p.season_number.unwrap_or(1),
                episode_number: p.episode_number.unwrap_or(1),
                air_date: p.uk_air_date.clone(),
                air_time: p.uk_air_time.clone(),
                provider_id: p.provider_id.clone(),
                provider_name: p.channel_name.clone(),
                is_free_to_air: false,
                deep_link: None,
                poster_url: None,
                description: p.description.clone(),
                network_name: Some(p.channel_name.clone()),
                show_id: None,
            })
            .collect())
    }

    async fn prune_expired_epg_programmes(
        &self,
        cutoff_uk_date: &str,
    ) -> Result<u64, EngineError> {
        let mut guard = self.programmes.write().await;
        let before = guard.len();
        guard.retain(|p| p.uk_air_date.as_str() >= cutoff_uk_date);
        Ok((before - guard.len()) as u64)
    }
}

#[async_trait]
impl WatchProviderCacheStore for MockEpgStore {
    async fn upsert_watch_provider_cache(
        &self,
        show_id: &str,
        season_number: i32,
        region: &str,
        provider_ids: &[String],
        raw_provider_names: &[String],
        fetched_at: &str,
    ) -> Result<(), EngineError> {
        self.provider_cache.write().await.insert(
            (show_id.to_string(), season_number, region.to_uppercase()),
            (
                provider_ids.to_vec(),
                raw_provider_names.to_vec(),
                fetched_at.to_string(),
            ),
        );
        Ok(())
    }

    async fn get_fresh_watch_provider_cache(
        &self,
        show_id: &str,
        season_number: i32,
        region: &str,
        _max_age_secs: u64,
    ) -> Result<Option<(Vec<String>, Vec<String>)>, EngineError> {
        let guard = self.provider_cache.read().await;
        Ok(guard
            .get(&(show_id.to_string(), season_number, region.to_uppercase()))
            .map(|(ids, names, _)| (ids.clone(), names.clone())))
    }
}
