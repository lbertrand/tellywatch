pub use crate::tmdb::mock::MockTmdbSeeder;
use async_trait::async_trait;
use shared::models::{DbStatus, EngineError, ExternalProviderSource, ProviderInfo, ScheduleItem};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;

use crate::traits::{ScheduleStore, StorageEngine, SubscriptionStore};

pub mod catalog;
pub use catalog::MockCatalogStore;

/// In-memory mock implementation of `StorageEngine` for testing.
#[derive(Debug, Clone)]
pub struct MockStorageEngine {
    health_status: Arc<Mutex<DbStatus>>,
    fail_initialize: Arc<AtomicBool>,
    initialized: Arc<AtomicBool>,
}

impl MockStorageEngine {
    /// Creates a new `MockStorageEngine` with default `DbStatus::Connected`.
    pub fn new() -> Self {
        Self {
            health_status: Arc::new(Mutex::new(DbStatus::Connected)),
            fail_initialize: Arc::new(AtomicBool::new(false)),
            initialized: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Configures the health status returned by `check_health`.
    pub fn with_health_status(self, status: DbStatus) -> Self {
        if let Ok(mut guard) = self.health_status.lock() {
            *guard = status;
        }
        self
    }

    /// Configures whether `initialize()` should fail.
    pub fn with_initialize_failure(self, fail: bool) -> Self {
        self.fail_initialize.store(fail, Ordering::SeqCst);
        self
    }

    /// Returns whether `initialize()` was called.
    pub fn is_initialized(&self) -> bool {
        self.initialized.load(Ordering::SeqCst)
    }
}

impl Default for MockStorageEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StorageEngine for MockStorageEngine {
    async fn initialize(&self) -> Result<(), EngineError> {
        if self.fail_initialize.load(Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock initialization failure".to_string(),
            ));
        }
        self.initialized.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn check_health(&self) -> Result<DbStatus, EngineError> {
        let guard = self
            .health_status
            .lock()
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        Ok(guard.clone())
    }
}

/// In-memory mock implementation of `SubscriptionStore` for testing.
#[derive(Debug, Clone)]
pub struct MockSubscriptionStore {
    providers: Arc<RwLock<Vec<ProviderInfo>>>,
    provider_regions: Arc<RwLock<HashMap<String, HashSet<String>>>>,
    external_ids: Arc<RwLock<HashMap<(String, String), String>>>,
}

impl MockSubscriptionStore {
    /// Creates a new `MockSubscriptionStore` pre-seeded with the 3 baseline UK providers enabled.
    pub fn new() -> Self {
        let default_providers = vec![
            ProviderInfo {
                id: "bbc_iplayer".into(),
                name: "BBC iPlayer".into(),
                provider_type: "seeded".into(),
                is_enabled: true,
                icon_slug: Some("bbc_iplayer".into()),
                display_priority: 1,
            },
            ProviderInfo {
                id: "itvx".into(),
                name: "ITVX".into(),
                provider_type: "seeded".into(),
                is_enabled: true,
                icon_slug: Some("itvx".into()),
                display_priority: 2,
            },
            ProviderInfo {
                id: "channel4".into(),
                name: "Channel 4".into(),
                provider_type: "seeded".into(),
                is_enabled: true,
                icon_slug: Some("channel4".into()),
                display_priority: 3,
            },
        ];

        let mut regions_map = HashMap::new();
        let mut gb_set = HashSet::new();
        gb_set.insert("bbc_iplayer".to_string());
        gb_set.insert("itvx".to_string());
        gb_set.insert("channel4".to_string());
        regions_map.insert("GB".to_string(), gb_set);

        let mut ext_map = HashMap::new();
        ext_map.insert(("tmdb".into(), "38".into()), "bbc_iplayer".into());
        ext_map.insert(("tmdb".into(), "41".into()), "itvx".into());
        ext_map.insert(("tmdb".into(), "103".into()), "channel4".into());

        for id in ["12", "37", "40", "101", "26"] {
            ext_map.insert(("tvmaze".into(), id.into()), "bbc_iplayer".into());
        }
        for id in ["35", "54"] {
            ext_map.insert(("tvmaze".into(), id.into()), "itvx".into());
        }
        for id in ["45", "41", "46", "52"] {
            ext_map.insert(("tvmaze".into(), id.into()), "channel4".into());
        }

        Self {
            providers: Arc::new(RwLock::new(default_providers)),
            provider_regions: Arc::new(RwLock::new(regions_map)),
            external_ids: Arc::new(RwLock::new(ext_map)),
        }
    }
}

impl Default for MockSubscriptionStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SubscriptionStore for MockSubscriptionStore {
    async fn get_all_providers(&self, region: &str) -> Result<Vec<ProviderInfo>, EngineError> {
        let regions = self.provider_regions.read().await;
        let allowed = match regions.get(region) {
            Some(set) => set.clone(),
            None => HashSet::new(),
        };

        let providers = self.providers.read().await;
        Ok(providers
            .iter()
            .filter(|p| allowed.contains(&p.id))
            .cloned()
            .collect())
    }

    async fn update_subscriptions(&self, enabled_ids: &[String]) -> Result<(), EngineError> {
        let mut guard = self.providers.write().await;
        let valid_ids: HashSet<String> = guard.iter().map(|p| p.id.clone()).collect();

        for id in enabled_ids {
            if !valid_ids.contains(id) {
                return Err(EngineError::NotFound(format!("Unknown provider ID: {id}")));
            }
        }

        for provider in guard.iter_mut() {
            provider.is_enabled = enabled_ids.contains(&provider.id);
        }

        Ok(())
    }

    async fn is_provider_enabled(&self, provider_id: &str) -> Result<bool, EngineError> {
        let guard = self.providers.read().await;
        guard
            .iter()
            .find(|p| p.id == provider_id)
            .map(|p| p.is_enabled)
            .ok_or_else(|| EngineError::NotFound(format!("Provider '{provider_id}' not found")))
    }

    async fn upsert_provider_with_external_id(
        &self,
        source: ExternalProviderSource,
        external_id: &str,
        name: &str,
        icon_slug: Option<&str>,
        region: &str,
    ) -> Result<ProviderInfo, EngineError> {
        let key = (source.as_str().to_string(), external_id.to_string());
        let ext_guard = self.external_ids.read().await;
        let existing_id = ext_guard.get(&key).cloned();
        drop(ext_guard);

        if let Some(id) = existing_id {
            let mut guard = self.providers.write().await;
            if let Some(p) = guard.iter_mut().find(|p| p.id == id) {
                p.name = name.to_string();
                if let Some(slug) = icon_slug {
                    p.icon_slug = Some(slug.to_string());
                }
                let mut reg_guard = self.provider_regions.write().await;
                reg_guard
                    .entry(region.to_string())
                    .or_default()
                    .insert(id.clone());
                return Ok(p.clone());
            }
        }

        let canonical_opt = crate::pure::ProviderNormalizer::normalize(name);
        let canonical_slug = canonical_opt.as_ref().map(|c| c.slug.as_str());
        let canonical_name = canonical_opt.as_ref().map(|c| c.name.as_str());

        let mut guard = self.providers.write().await;
        if let Some(p) = guard.iter_mut().find(|p| {
            canonical_slug.is_some_and(|s| p.id == s)
                || p.id == name
                || canonical_name.is_some_and(|n| p.name.eq_ignore_ascii_case(n))
                || p.name.eq_ignore_ascii_case(name)
        }) {
            let id = p.id.clone();
            let p_clone = p.clone();
            drop(guard);

            let mut ext_guard = self.external_ids.write().await;
            ext_guard.insert(key, id.clone());

            let mut reg_guard = self.provider_regions.write().await;
            reg_guard.entry(region.to_string()).or_default().insert(id);

            return Ok(p_clone);
        }

        let new_id = uuid::Uuid::new_v4().to_string();
        let new_info = ProviderInfo {
            id: new_id.clone(),
            name: name.to_string(),
            provider_type: "dynamic".to_string(),
            is_enabled: false,
            icon_slug: icon_slug.map(|s| s.to_string()),
            display_priority: 100,
        };

        guard.push(new_info.clone());

        let mut ext_guard = self.external_ids.write().await;
        ext_guard.insert(key, new_id.clone());

        let mut reg_guard = self.provider_regions.write().await;
        reg_guard
            .entry(region.to_string())
            .or_default()
            .insert(new_id);

        Ok(new_info)
    }

    async fn find_provider_by_external_id(
        &self,
        source: ExternalProviderSource,
        external_id: &str,
    ) -> Result<Option<String>, EngineError> {
        let key = (source.as_str().to_string(), external_id.to_string());
        let ext_guard = self.external_ids.read().await;
        Ok(ext_guard.get(&key).cloned())
    }

    async fn cache_tvmaze_mapping(
        &self,
        provider_id: &str,
        network_id: &str,
    ) -> Result<(), EngineError> {
        let key = ("tvmaze".to_string(), network_id.to_string());
        let mut ext_guard = self.external_ids.write().await;
        ext_guard.insert(key, provider_id.to_string());
        Ok(())
    }

    async fn upsert_grouped_providers(
        &self,
        providers: &[crate::pure::GroupedProvider],
        region: &str,
    ) -> Result<usize, EngineError> {
        let mut p_guard = self.providers.write().await;
        let mut ext_guard = self.external_ids.write().await;
        let mut reg_guard = self.provider_regions.write().await;

        for group in providers {
            if let Some(existing) = p_guard.iter_mut().find(|p| p.id == group.slug) {
                existing.name = group.name.clone();
                if let Some(ref icon) = group.icon_slug {
                    existing.icon_slug = Some(icon.clone());
                }
                existing.display_priority = existing.display_priority.min(group.display_priority);
            } else {
                p_guard.push(ProviderInfo {
                    id: group.slug.clone(),
                    name: group.name.clone(),
                    provider_type: "dynamic".to_string(),
                    is_enabled: false,
                    icon_slug: group.icon_slug.clone(),
                    display_priority: group.display_priority,
                });
            }

            reg_guard
                .entry(region.to_string())
                .or_default()
                .insert(group.slug.clone());

            for variant in &group.raw_variants {
                let key = (
                    variant.source.as_str().to_string(),
                    variant.external_id.clone(),
                );
                ext_guard.insert(key, group.slug.clone());
            }
        }

        Ok(providers.len())
    }
}

/// Mock implementation of `ScheduleStore` for unit and integration testing.
#[derive(Debug, Clone, Default)]
pub struct MockScheduleStore {
    items: Arc<RwLock<Vec<ScheduleItem>>>,
}

impl MockScheduleStore {
    /// Creates a new empty `MockScheduleStore`.
    pub fn new() -> Self {
        Self {
            items: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Creates a new `MockScheduleStore` pre-seeded with items.
    pub fn with_items(items: Vec<ScheduleItem>) -> Self {
        Self {
            items: Arc::new(RwLock::new(items)),
        }
    }
}

#[async_trait]
impl ScheduleStore for MockScheduleStore {
    async fn get_filtered_schedule(&self) -> Result<Vec<ScheduleItem>, EngineError> {
        let guard = self.items.read().await;
        let mut items = guard.clone();
        items.sort_by(|a, b| {
            b.is_free_to_air
                .cmp(&a.is_free_to_air)
                .then_with(|| a.air_date.cmp(&b.air_date))
                .then_with(|| a.air_time.cmp(&b.air_time))
                .then_with(|| a.show_title.cmp(&b.show_title))
        });
        Ok(items)
    }

    async fn insert_schedule_items(&self, items: &[ScheduleItem]) -> Result<(), EngineError> {
        let mut guard = self.items.write().await;
        for item in items {
            if let Some(pos) = guard.iter().position(|existing| existing.id == item.id) {
                guard[pos] = item.clone();
            } else {
                guard.push(item.clone());
            }
        }
        Ok(())
    }
}

/// In-memory mock implementation of `WatchlistStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockWatchlistStore {
    pub watchlist: Arc<RwLock<HashSet<String>>>,
    pub seasons: Arc<RwLock<HashMap<String, Vec<shared::models::SeasonSummary>>>>,
    pub episodes: Arc<RwLock<HashMap<String, Vec<shared::models::EpisodeRecord>>>>,
    pub watched: Arc<RwLock<HashSet<(String, u32, u32)>>>,
    pub episodes_status: Arc<RwLock<HashMap<String, shared::models::EpisodeSyncStatus>>>,
}

impl MockWatchlistStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl crate::traits::WatchlistStore for MockWatchlistStore {
    async fn get_watchlist(&self) -> Result<Vec<shared::models::WatchlistEntry>, EngineError> {
        let wl = self.watchlist.read().await;
        let mut entries = Vec::new();
        for show_id in wl.iter() {
            let progress = self.get_show_progress(show_id).await?.unwrap_or_default();
            entries.push(shared::models::WatchlistEntry {
                show_id: show_id.clone(),
                title: show_id.clone(),
                poster_url: None,
                progress,
                in_watchlist: true,
            });
        }
        Ok(entries)
    }

    async fn add_to_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let mut wl = self.watchlist.write().await;
        wl.insert(show_id.to_string());
        Ok(())
    }

    async fn remove_from_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let mut wl = self.watchlist.write().await;
        wl.remove(show_id);
        Ok(())
    }

    async fn is_in_watchlist(&self, show_id: &str) -> Result<bool, EngineError> {
        let wl = self.watchlist.read().await;
        Ok(wl.contains(show_id))
    }

    async fn get_show_progress(
        &self,
        show_id: &str,
    ) -> Result<Option<shared::models::ShowProgress>, EngineError> {
        let eps = self.episodes.read().await;
        let show_eps = eps.get(show_id).cloned().unwrap_or_default();
        let total_episodes = show_eps.len() as u32;

        let watched = self.watched.read().await;
        let watched_episodes = show_eps
            .iter()
            .filter(|e| watched.contains(&(show_id.to_string(), e.season_number, e.episode_number)))
            .count() as u32;

        let percentage = if total_episodes > 0 {
            (watched_episodes as f32 / total_episodes as f32) * 100.0
        } else {
            0.0
        };
        let is_completed = total_episodes > 0 && watched_episodes >= total_episodes;

        let mut sorted_eps = show_eps.clone();
        sorted_eps.sort_by_key(|e| (e.season_number, e.episode_number));
        let up_next = sorted_eps
            .into_iter()
            .find(|e| !watched.contains(&(show_id.to_string(), e.season_number, e.episode_number)))
            .map(|e| shared::models::UpNextEpisode {
                season_number: e.season_number,
                episode_number: e.episode_number,
                title: e.name,
                air_date: e.air_date,
            });

        Ok(Some(shared::models::ShowProgress {
            total_episodes,
            watched_episodes,
            percentage,
            up_next,
            is_completed,
        }))
    }

    async fn set_episode_watched(
        &self,
        show_id: &str,
        season_num: u32,
        ep_num: u32,
        is_watched: bool,
    ) -> Result<(), EngineError> {
        let mut watched = self.watched.write().await;
        let key = (show_id.to_string(), season_num, ep_num);
        if is_watched {
            watched.insert(key);
        } else {
            watched.remove(&key);
        }
        Ok(())
    }

    async fn set_season_watched(
        &self,
        show_id: &str,
        season_num: u32,
        is_watched: bool,
    ) -> Result<(), EngineError> {
        let eps = self.episodes.read().await;
        let mut watched = self.watched.write().await;
        if let Some(show_eps) = eps.get(show_id) {
            for ep in show_eps.iter().filter(|e| e.season_number == season_num) {
                let key = (show_id.to_string(), ep.season_number, ep.episode_number);
                if is_watched {
                    watched.insert(key);
                } else {
                    watched.remove(&key);
                }
            }
        }
        Ok(())
    }

    async fn reset_show_progress(&self, show_id: &str) -> Result<(), EngineError> {
        let mut watched = self.watched.write().await;
        watched.retain(|(s, _, _)| s != show_id);
        Ok(())
    }

    async fn get_shows_missing_episodes(&self, limit: usize) -> Result<Vec<String>, EngineError> {
        let statuses = self.episodes_status.read().await;
        let missing: Vec<String> = statuses
            .iter()
            .filter(|(_, status)| **status == shared::models::EpisodeSyncStatus::Pending)
            .take(limit)
            .map(|(id, _)| id.clone())
            .collect();
        Ok(missing)
    }

    async fn upsert_seasons_and_episodes_bulk(
        &self,
        show_id: &str,
        seasons: &[shared::models::SeasonSummary],
        episodes: &[shared::models::EpisodeRecord],
    ) -> Result<(), EngineError> {
        let mut s_map = self.seasons.write().await;
        s_map.insert(show_id.to_string(), seasons.to_vec());

        let mut e_map = self.episodes.write().await;
        e_map.insert(show_id.to_string(), episodes.to_vec());

        let mut statuses = self.episodes_status.write().await;
        statuses.insert(
            show_id.to_string(),
            shared::models::EpisodeSyncStatus::Completed,
        );
        Ok(())
    }

    async fn mark_episodes_status(
        &self,
        show_id: &str,
        status: shared::models::EpisodeSyncStatus,
    ) -> Result<(), EngineError> {
        let mut statuses = self.episodes_status.write().await;
        statuses.insert(show_id.to_string(), status);
        Ok(())
    }
}
