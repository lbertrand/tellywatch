pub use crate::tmdb::mock::MockTmdbSeeder;
use async_trait::async_trait;
use shared::models::{DbStatus, EngineError, ExternalProviderSource, ProviderInfo, ScheduleItem};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;

use crate::traits::{ScheduleStore, StorageEngine, SubscriptionStore};

pub mod catalog;
pub mod dashboard;
pub use catalog::MockCatalogStore;
pub use dashboard::MockDashboardStore;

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

#[async_trait]
impl crate::traits::DashboardStore for MockStorageEngine {
    async fn get_upcoming_drops(
        &self,
    ) -> Result<Vec<shared::models::UpcomingDropCard>, EngineError> {
        Ok(Vec::new())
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
pub mod watchlist;
pub use watchlist::MockWatchlistStore;

/// In-memory mock implementation of `ShowDetailStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockShowDetailStore {
    shows: Arc<RwLock<HashMap<String, shared::models::RichShowDetail>>>,
    stale_shows: Arc<RwLock<HashSet<String>>>,
    attempted: Arc<RwLock<HashSet<String>>>,
    pub unavailable: Arc<RwLock<HashSet<String>>>,
    last_delta_sweep_at: Arc<RwLock<Option<String>>>,
}

impl MockShowDetailStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_shows(shows: Vec<shared::models::RichShowDetail>) -> Self {
        let mut map = HashMap::new();
        for s in shows {
            map.insert(s.id.clone(), s);
        }
        Self {
            shows: Arc::new(RwLock::new(map)),
            stale_shows: Arc::new(RwLock::new(HashSet::new())),
            attempted: Arc::new(RwLock::new(HashSet::new())),
            unavailable: Arc::new(RwLock::new(HashSet::new())),
            last_delta_sweep_at: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn is_attempted(&self, show_id: &str) -> bool {
        self.attempted.read().await.contains(show_id)
    }
}

#[async_trait]
impl crate::traits::ShowDetailStore for MockShowDetailStore {
    async fn get_show_detail(
        &self,
        show_id: &str,
    ) -> Result<Option<shared::models::RichShowDetail>, EngineError> {
        Ok(self.shows.read().await.get(show_id).cloned())
    }

    async fn upsert_rich_show_detail(
        &self,
        detail: &shared::models::RichShowDetail,
        _seasons: &[shared::models::SeasonSummary],
        _episodes: &[shared::models::EpisodeRecord],
    ) -> Result<(), EngineError> {
        self.shows
            .write()
            .await
            .insert(detail.id.clone(), detail.clone());
        self.stale_shows.write().await.remove(&detail.id);
        Ok(())
    }

    async fn mark_show_stale_for_delta(&self, show_ids: &[String]) -> Result<(), EngineError> {
        let mut guard = self.stale_shows.write().await;
        for id in show_ids {
            guard.insert(id.clone());
        }
        Ok(())
    }

    async fn get_shows_needing_update(&self, limit: usize) -> Result<Vec<String>, EngineError> {
        let guard = self.stale_shows.read().await;
        Ok(guard.iter().take(limit).cloned().collect())
    }

    async fn record_last_attempted(&self, show_id: &str) -> Result<(), EngineError> {
        self.attempted.write().await.insert(show_id.to_string());
        Ok(())
    }

    async fn mark_show_unavailable(&self, show_id: &str) -> Result<(), EngineError> {
        self.unavailable.write().await.insert(show_id.to_string());
        self.stale_shows.write().await.remove(show_id);
        Ok(())
    }

    async fn get_last_delta_sweep_at(&self) -> Result<Option<String>, EngineError> {
        Ok(self.last_delta_sweep_at.read().await.clone())
    }

    async fn set_last_delta_sweep_at(&self, timestamp: &str) -> Result<(), EngineError> {
        *self.last_delta_sweep_at.write().await = Some(timestamp.to_string());
        Ok(())
    }
}

/// In-memory mock implementation of `QueueStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockQueueStore {
    tmdb_jobs: Arc<RwLock<Vec<crate::traits::TmdbJob>>>,
    image_jobs: Arc<RwLock<Vec<crate::traits::ImageJob>>>,
    season_providers: Arc<RwLock<Vec<crate::traits::SeasonProviderRecord>>>,
    next_id: Arc<RwLock<i64>>,
}

impl MockQueueStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl crate::traits::QueueStore for MockQueueStore {
    async fn push_tmdb_job(
        &self,
        job_type: &str,
        show_id: &str,
        season_number: i32,
        priority: i32,
        popularity: f64,
    ) -> Result<(), EngineError> {
        let mut jobs = self.tmdb_jobs.write().await;
        if let Some(existing) = jobs
            .iter_mut()
            .find(|j| j.job_type == job_type && j.show_id == show_id && j.season_number == season_number)
        {
            existing.priority = existing.priority.max(priority);
            existing.popularity = existing.popularity.max(popularity);
            if existing.status == 2 {
                existing.status = 0;
            }
        } else {
            let mut id_guard = self.next_id.write().await;
            *id_guard += 1;
            jobs.push(crate::traits::TmdbJob {
                id: *id_guard,
                priority,
                popularity,
                job_type: job_type.to_string(),
                show_id: show_id.to_string(),
                season_number,
                status: 0,
                attempts: 0,
                scheduled_at: "2026-01-01T00:00:00Z".to_string(),
                created_at: "2026-01-01T00:00:00Z".to_string(),
            });
        }
        Ok(())
    }

    async fn claim_tmdb_jobs(
        &self,
        limit: usize,
        _lease_secs: u32,
    ) -> Result<Vec<crate::traits::TmdbJob>, EngineError> {
        let mut jobs = self.tmdb_jobs.write().await;
        jobs.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| b.popularity.total_cmp(&a.popularity))
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut claimed = Vec::new();
        for job in jobs.iter_mut() {
            if job.status == 0 && claimed.len() < limit {
                job.status = 1;
                job.attempts += 1;
                claimed.push(job.clone());
            }
        }
        Ok(claimed)
    }

    async fn complete_tmdb_job(&self, id: i64) -> Result<(), EngineError> {
        let mut jobs = self.tmdb_jobs.write().await;
        jobs.retain(|j| j.id != id);
        Ok(())
    }

    async fn fail_tmdb_job(
        &self,
        id: i64,
        retry_backoff_secs: Option<u64>,
    ) -> Result<(), EngineError> {
        let mut jobs = self.tmdb_jobs.write().await;
        if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
            job.status = if retry_backoff_secs.is_some() { 0 } else { 2 };
        }
        Ok(())
    }

    async fn is_show_pending_hydration(&self, show_id: &str) -> Result<bool, EngineError> {
        let jobs = self.tmdb_jobs.read().await;
        Ok(jobs.iter().any(|j| j.show_id == show_id && (j.status == 0 || j.status == 1)))
    }

    async fn push_image_job(
        &self,
        show_id: &str,
        image_type: &str,
        image_url: &str,
        priority: i32,
    ) -> Result<(), EngineError> {
        let mut jobs = self.image_jobs.write().await;
        if let Some(existing) = jobs
            .iter_mut()
            .find(|j| j.show_id == show_id && j.image_type == image_type && j.image_url == image_url)
        {
            existing.priority = existing.priority.max(priority);
            if existing.status == 2 {
                existing.status = 0;
            }
        } else {
            let mut id_guard = self.next_id.write().await;
            *id_guard += 1;
            jobs.push(crate::traits::ImageJob {
                id: *id_guard,
                priority,
                show_id: show_id.to_string(),
                image_type: image_type.to_string(),
                image_url: image_url.to_string(),
                status: 0,
                attempts: 0,
                scheduled_at: "2026-01-01T00:00:00Z".to_string(),
                created_at: "2026-01-01T00:00:00Z".to_string(),
            });
        }
        Ok(())
    }

    async fn claim_image_jobs(
        &self,
        limit: usize,
        _lease_secs: u32,
    ) -> Result<Vec<crate::traits::ImageJob>, EngineError> {
        let mut jobs = self.image_jobs.write().await;
        jobs.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        let mut claimed = Vec::new();
        for job in jobs.iter_mut() {
            if job.status == 0 && claimed.len() < limit {
                job.status = 1;
                job.attempts += 1;
                claimed.push(job.clone());
            }
        }
        Ok(claimed)
    }

    async fn complete_image_job(&self, id: i64) -> Result<(), EngineError> {
        let mut jobs = self.image_jobs.write().await;
        jobs.retain(|j| j.id != id);
        Ok(())
    }

    async fn fail_image_job(
        &self,
        id: i64,
        retry_backoff_secs: Option<u64>,
    ) -> Result<(), EngineError> {
        let mut jobs = self.image_jobs.write().await;
        if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
            job.status = if retry_backoff_secs.is_some() { 0 } else { 2 };
        }
        Ok(())
    }

    async fn insert_season_providers(
        &self,
        providers: &[crate::traits::SeasonProviderRecord],
    ) -> Result<(), EngineError> {
        let mut list = self.season_providers.write().await;
        for p in providers {
            list.retain(|existing| {
                !(existing.show_id == p.show_id
                    && existing.season_number == p.season_number
                    && existing.provider_id == p.provider_id
                    && existing.region == p.region)
            });
            list.push(p.clone());
        }
        Ok(())
    }

    async fn get_season_providers(
        &self,
        show_id: &str,
        season_number: i32,
    ) -> Result<Vec<crate::traits::SeasonProviderRecord>, EngineError> {
        let list = self.season_providers.read().await;
        Ok(list
            .iter()
            .filter(|p| p.show_id == show_id && p.season_number == season_number)
            .cloned()
            .collect())
    }

    async fn get_queue_stats(&self) -> Result<crate::traits::QueueStats, EngineError> {
        let tmdb = self.tmdb_jobs.read().await;
        let img = self.image_jobs.read().await;
        Ok(crate::traits::QueueStats {
            tmdb_pending: tmdb.iter().filter(|j| j.status == 0).count() as u64,
            tmdb_in_progress: tmdb.iter().filter(|j| j.status == 1).count() as u64,
            image_pending: img.iter().filter(|j| j.status == 0).count() as u64,
            image_in_progress: img.iter().filter(|j| j.status == 1).count() as u64,
        })
    }
}
