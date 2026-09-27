pub use crate::tmdb::mock::MockTmdbSeeder;
use async_trait::async_trait;
use shared::models::{DbStatus, EngineError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::traits::StorageEngine;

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

/// Mock implementation of `SubscriptionStore` for unit and integration testing.
#[derive(Debug, Clone)]
pub struct MockSubscriptionStore {
    providers: Arc<tokio::sync::RwLock<Vec<shared::models::ProviderInfo>>>,
}

impl MockSubscriptionStore {
    /// Creates a new `MockSubscriptionStore` pre-seeded with the 9 canonical UK providers enabled.
    pub fn new() -> Self {
        use shared::models::ProviderInfo;
        let default_providers = vec![
            ProviderInfo {
                id: "bbc_iplayer".into(),
                name: "BBC iPlayer".into(),
                provider_type: "free_to_air".into(),
                is_enabled: true,
                icon_slug: Some("bbc_iplayer".into()),
            },
            ProviderInfo {
                id: "itvx".into(),
                name: "ITVX".into(),
                provider_type: "free_to_air".into(),
                is_enabled: true,
                icon_slug: Some("itvx".into()),
            },
            ProviderInfo {
                id: "channel4".into(),
                name: "Channel 4".into(),
                provider_type: "free_to_air".into(),
                is_enabled: true,
                icon_slug: Some("channel4".into()),
            },
            ProviderInfo {
                id: "sky_tv".into(),
                name: "Sky TV".into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: Some("sky_tv".into()),
            },
            ProviderInfo {
                id: "netflix_uk".into(),
                name: "Netflix UK".into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: Some("netflix_uk".into()),
            },
            ProviderInfo {
                id: "disney_plus_uk".into(),
                name: "Disney+ UK".into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: Some("disney_plus_uk".into()),
            },
            ProviderInfo {
                id: "apple_tv_plus".into(),
                name: "Apple TV+".into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: Some("apple_tv_plus".into()),
            },
            ProviderInfo {
                id: "prime_video_uk".into(),
                name: "Prime Video UK".into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: Some("prime_video_uk".into()),
            },
            ProviderInfo {
                id: "now_tv".into(),
                name: "NOW".into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: Some("now_tv".into()),
            },
            ProviderInfo {
                id: "paramount_plus".into(),
                name: "Paramount+".into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: Some("paramount_plus".into()),
            },
        ];

        Self {
            providers: Arc::new(tokio::sync::RwLock::new(default_providers)),
        }
    }
}

impl Default for MockSubscriptionStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl crate::traits::SubscriptionStore for MockSubscriptionStore {
    async fn get_all_providers(&self) -> Result<Vec<shared::models::ProviderInfo>, EngineError> {
        Ok(self.providers.read().await.clone())
    }

    async fn update_subscriptions(&self, enabled_ids: &[String]) -> Result<(), EngineError> {
        let mut guard = self.providers.write().await;
        let valid_ids: std::collections::HashSet<String> =
            guard.iter().map(|p| p.id.clone()).collect();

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
}

/// Mock implementation of `ScheduleStore` for unit and integration testing.
#[derive(Debug, Clone, Default)]
pub struct MockScheduleStore {
    items: Arc<tokio::sync::RwLock<Vec<shared::models::ScheduleItem>>>,
}

impl MockScheduleStore {
    /// Creates a new empty `MockScheduleStore`.
    pub fn new() -> Self {
        Self {
            items: Arc::new(tokio::sync::RwLock::new(Vec::new())),
        }
    }

    /// Creates a new `MockScheduleStore` pre-seeded with items.
    pub fn with_items(items: Vec<shared::models::ScheduleItem>) -> Self {
        Self {
            items: Arc::new(tokio::sync::RwLock::new(items)),
        }
    }
}

#[async_trait]
impl crate::traits::ScheduleStore for MockScheduleStore {
    async fn get_filtered_schedule(
        &self,
    ) -> Result<Vec<shared::models::ScheduleItem>, EngineError> {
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

    async fn insert_schedule_items(
        &self,
        items: &[shared::models::ScheduleItem],
    ) -> Result<(), EngineError> {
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

/// Mock implementation of `CatalogStore` for unit and integration testing.
#[derive(Debug, Clone, Default)]
pub struct MockCatalogStore {
    shows: Arc<tokio::sync::RwLock<Vec<shared::models::ShowSearchResult>>>,
    metadata: Arc<tokio::sync::RwLock<Option<shared::models::CatalogSyncMetadata>>>,
}

impl MockCatalogStore {
    /// Creates a new empty `MockCatalogStore`.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl crate::traits::CatalogStore for MockCatalogStore {
    async fn search_shows(
        &self,
        query: &str,
    ) -> Result<Vec<shared::models::ShowSearchResult>, EngineError> {
        let guard = self.shows.read().await;
        let query_lower = query.trim().to_lowercase();
        if query_lower.len() < 2 {
            return Ok(Vec::new());
        }
        let mut results: Vec<shared::models::ShowSearchResult> = guard
            .iter()
            .filter(|show| {
                show.title.to_lowercase().contains(&query_lower)
                    || show
                        .overview
                        .as_ref()
                        .map(|o| o.to_lowercase().contains(&query_lower))
                        .unwrap_or(false)
            })
            .cloned()
            .collect();
        results.sort_by(|a, b| {
            b.popularity
                .unwrap_or(0.0)
                .partial_cmp(&a.popularity.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        results.truncate(20);
        Ok(results)
    }

    async fn upsert_shows(
        &self,
        shows: &[shared::models::ShowSearchResult],
    ) -> Result<(), EngineError> {
        let mut guard = self.shows.write().await;
        for show in shows {
            if let Some(pos) = guard.iter().position(|existing| existing.id == show.id) {
                guard[pos] = show.clone();
            } else {
                guard.push(show.clone());
            }
        }
        Ok(())
    }

    async fn get_catalog_stats(&self) -> Result<shared::models::CatalogStats, EngineError> {
        let guard = self.shows.read().await;
        let detailed_count = guard
            .iter()
            .filter(|s| {
                s.overview.is_some()
                    || s.poster_url
                        .as_deref()
                        .map(|u| !u.is_empty())
                        .unwrap_or(false)
            })
            .count() as u64;
        let meta_guard = self.metadata.read().await;
        Ok(shared::models::CatalogStats {
            total_shows: guard.len() as u64,
            detailed_shows: detailed_count,
            last_synced_at: meta_guard.as_ref().map(|m| m.last_synced_at.clone()),
        })
    }

    async fn get_sync_metadata(
        &self,
    ) -> Result<Option<shared::models::CatalogSyncMetadata>, EngineError> {
        let guard = self.metadata.read().await;
        Ok(guard.clone())
    }

    async fn set_sync_metadata(
        &self,
        metadata: &shared::models::CatalogSyncMetadata,
    ) -> Result<(), EngineError> {
        let mut guard = self.metadata.write().await;
        *guard = Some(metadata.clone());
        Ok(())
    }

    async fn get_unhydrated_popular_shows(&self, limit: usize) -> Result<Vec<String>, EngineError> {
        let guard = self.shows.read().await;
        let mut unhydrated: Vec<&shared::models::ShowSearchResult> = guard
            .iter()
            .filter(|show| match &show.poster_url {
                Some(url) => {
                    url != "none"
                        && !url.starts_with("/api/v1/images/posters/")
                        && !url.contains("/posters/")
                }
                None => true,
            })
            .collect();
        unhydrated.sort_by(|a, b| {
            b.popularity
                .unwrap_or(0.0)
                .partial_cmp(&a.popularity.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let ids = unhydrated
            .into_iter()
            .take(limit)
            .map(|s| s.id.clone())
            .collect();
        Ok(ids)
    }

    async fn update_show_metadata(
        &self,
        id: &str,
        poster_url: Option<&str>,
        release_year: Option<u32>,
        overview: Option<&str>,
    ) -> Result<(), EngineError> {
        let mut guard = self.shows.write().await;
        if let Some(show) = guard.iter_mut().find(|s| s.id == id) {
            if let Some(url) = poster_url {
                show.poster_url = Some(url.to_string());
            }
            if let Some(year) = release_year {
                show.release_year = Some(year);
            }
            if let Some(ov) = overview {
                show.overview = Some(ov.to_string());
            }
        }
        Ok(())
    }

    async fn get_show_by_id(
        &self,
        id: &str,
    ) -> Result<Option<shared::models::ShowSearchResult>, EngineError> {
        let guard = self.shows.read().await;
        Ok(guard.iter().find(|s| s.id == id).cloned())
    }

    async fn get_existing_show_titles(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, EngineError> {
        let guard = self.shows.read().await;
        let map = guard
            .iter()
            .map(|s| (s.id.clone(), s.title.clone()))
            .collect();
        Ok(map)
    }
}
