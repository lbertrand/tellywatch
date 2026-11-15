use async_trait::async_trait;
use engine::traits::{
    CatalogStore, ConfigStore, DashboardStore, ShowDetailStore, ShowMetadataUpdate,
};
use shared::models::{
    CatalogStats, CatalogSyncMetadata, ConfigError, EngineError, ShowSearchResult,
};
use std::collections::HashMap;

struct MinimalConfigStore;

#[async_trait]
impl ConfigStore for MinimalConfigStore {
    async fn get_tmdb_api_key(&self) -> Result<Option<String>, ConfigError> {
        Ok(None)
    }

    async fn set_tmdb_api_key(&self, _key: &str) -> Result<(), ConfigError> {
        Ok(())
    }
}

#[tokio::test]
async fn test_config_store_default_methods() {
    let store = MinimalConfigStore;
    assert_eq!(store.get_region().await.unwrap(), "GB");
    assert!(store.set_region("US").await.is_ok());
    assert_eq!(store.get_prefetch_concurrency().await.unwrap(), None);
    assert!(store.set_prefetch_concurrency(4).await.is_ok());
}

struct MinimalCatalogStore {
    shows: HashMap<String, ShowSearchResult>,
}

#[async_trait]
impl CatalogStore for MinimalCatalogStore {
    async fn search_shows(&self, _query: &str) -> Result<Vec<ShowSearchResult>, EngineError> {
        Ok(Vec::new())
    }

    async fn upsert_shows(&self, _shows: &[ShowSearchResult]) -> Result<(), EngineError> {
        Ok(())
    }

    async fn get_catalog_stats(&self) -> Result<CatalogStats, EngineError> {
        Ok(CatalogStats {
            total_shows: 0,
            last_synced_at: None,
            detailed_shows: 0,
            cached_images: 0,
            total_images: 0,
            shows_with_episodes: 0,
            pending_updates: 0,
        })
    }

    async fn get_sync_metadata(&self) -> Result<Option<CatalogSyncMetadata>, EngineError> {
        Ok(None)
    }

    async fn set_sync_metadata(&self, _metadata: &CatalogSyncMetadata) -> Result<(), EngineError> {
        Ok(())
    }

    async fn get_shows_needing_hydration(
        &self,
        _limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        Ok(self.shows.values().cloned().collect())
    }

    async fn update_show_metadata(
        &self,
        _id: &str,
        _poster_url: Option<&str>,
        _release_year: Option<u32>,
        _overview: Option<&str>,
        _imdb_id: Option<&str>,
        _tvdb_id: Option<&str>,
    ) -> Result<(), EngineError> {
        Ok(())
    }

    async fn get_show_by_id(&self, id: &str) -> Result<Option<ShowSearchResult>, EngineError> {
        Ok(self.shows.get(id).cloned())
    }
}

#[tokio::test]
async fn test_catalog_store_default_methods() {
    let mut shows = HashMap::new();
    shows.insert(
        "show1".to_string(),
        ShowSearchResult {
            id: "show1".to_string(),
            title: "Test Show".to_string(),
            poster_url: Some("https://example.com/poster.jpg".to_string()),
            release_year: Some(2024),
            overview: Some("Overview".to_string()),
            provider_ids: vec!["bbc_iplayer".into()],
            popularity: Some(100.0),
            imdb_id: None,
            tvdb_id: None,
        },
    );

    let store = MinimalCatalogStore { shows };

    let updates = vec![ShowMetadataUpdate {
        id: "show1".to_string(),
        poster_url: Some("https://example.com/new.jpg".to_string()),
        release_year: Some(2025),
        overview: Some("New Overview".to_string()),
        imdb_id: None,
        tvdb_id: None,
        ..Default::default()
    }];
    assert!(store.update_shows_metadata_batch(&updates).await.is_ok());

    let raw_poster = store.get_raw_poster_url("show1").await.unwrap();
    assert_eq!(
        raw_poster,
        Some("https://example.com/poster.jpg".to_string())
    );

    let missing_poster = store.get_raw_poster_url("missing").await.unwrap();
    assert_eq!(missing_poster, None);

    let titles = store.get_existing_show_titles().await.unwrap();
    assert!(titles.is_empty());

    let needing_hydration = store.get_shows_needing_hydration(10).await.unwrap();
    assert_eq!(needing_hydration.len(), 1);
    assert_eq!(needing_hydration[0].id, "show1");

    assert_eq!(store.get_show_id_by_imdb("tt123456").await.unwrap(), None);
    assert_eq!(store.get_raw_backdrop_url("show1").await.unwrap(), None);
}

struct MinimalMetadataProvider;

#[async_trait]
impl engine::traits::MetadataProvider for MinimalMetadataProvider {
    async fn fetch_streaming_schedule(
        &self,
        _api_key: &str,
        _providers: &[String],
    ) -> Result<Vec<shared::models::ScheduleItem>, EngineError> {
        Ok(Vec::new())
    }
}

struct MinimalTmdbSeeder;

#[async_trait]
impl engine::traits::TmdbSeeder for MinimalTmdbSeeder {
    async fn sync_catalog(
        &self,
        _store: &dyn CatalogStore,
        _force: bool,
    ) -> Result<shared::models::SyncOutcome, EngineError> {
        Ok(shared::models::SyncOutcome::Success)
    }
}

#[tokio::test]
async fn test_metadata_provider_and_seeder_default_methods() {
    use engine::traits::{MetadataProvider, TmdbSeeder};
    let provider = MinimalMetadataProvider;
    let providers = provider
        .fetch_available_providers("key", "GB")
        .await
        .unwrap();
    assert!(providers.is_empty());

    let seeder = MinimalTmdbSeeder;
    assert!(!seeder.is_syncing());
}

struct MinimalShowDetailStore;

#[async_trait]
impl engine::traits::ShowDetailStore for MinimalShowDetailStore {
    async fn get_show_detail(
        &self,
        _show_id: &str,
    ) -> Result<Option<shared::models::RichShowDetail>, EngineError> {
        Ok(None)
    }

    async fn upsert_rich_show_detail(
        &self,
        _detail: &shared::models::RichShowDetail,
        _seasons: &[shared::models::SeasonSummary],
        _episodes: &[shared::models::EpisodeRecord],
    ) -> Result<(), EngineError> {
        Ok(())
    }

    async fn mark_show_stale_for_delta(&self, _show_ids: &[String]) -> Result<(), EngineError> {
        Ok(())
    }
}

#[tokio::test]
async fn test_show_detail_store_default_methods() {
    let store = MinimalShowDetailStore;
    assert!(store.get_shows_needing_update(10).await.unwrap().is_empty());
    assert!(store.record_last_attempted("show-1").await.is_ok());
    assert!(store.mark_show_unavailable("show-1").await.is_ok());
}

struct MinimalDashboardStore;

#[async_trait]
impl engine::traits::DashboardStore for MinimalDashboardStore {
    async fn get_upcoming_drops(
        &self,
    ) -> Result<Vec<shared::models::UpcomingDropCard>, EngineError> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn test_dashboard_store_default_methods() {
    let store = MinimalDashboardStore;
    assert!(store
        .get_upcoming_drops_from("2026-11-06")
        .await
        .unwrap()
        .is_empty());
    assert!(store.get_trending_shows().await.unwrap().is_empty());
    assert!(store.get_continue_watching().await.unwrap().is_empty());
    let data = store.get_dashboard_data().await.unwrap();
    assert!(data.upcoming_drops.is_empty());
    assert!(data.trending_shows.is_empty());
    assert!(data.continue_watching.is_empty());
    assert!(data.up_next.is_empty());
    let data_from = store.get_dashboard_data_from("2026-11-06").await.unwrap();
    assert!(data_from.upcoming_drops.is_empty());
    assert!(data_from.trending_shows.is_empty());
}
