use async_trait::async_trait;
use engine::traits::{
    CatalogEnricher, CatalogStore, ConfigStore, DashboardStore, ImageCacheStore, ShowDetailStore,
    ShowMetadataUpdate,
};
use shared::models::{
    CatalogStats, CatalogSyncMetadata, ConfigError, EngineError, ShowSearchResult,
};
use std::collections::HashMap;
use std::sync::Arc;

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

    async fn get_unhydrated_popular_shows(
        &self,
        _limit: usize,
    ) -> Result<Vec<String>, EngineError> {
        Ok(vec!["show1".to_string(), "missing".to_string()])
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

    let unhydrated = store.get_unhydrated_shows_metadata(10).await.unwrap();
    assert_eq!(unhydrated.len(), 1);
    assert_eq!(unhydrated[0].id, "show1");

    let needing_meta = store.get_shows_needing_metadata(10).await.unwrap();
    assert_eq!(needing_meta.len(), 1);

    let needing_img = store.get_shows_needing_image_cache(10).await.unwrap();
    assert!(needing_img.is_empty());

    let updates = vec![ShowMetadataUpdate {
        id: "show1".to_string(),
        poster_url: Some("https://example.com/new.jpg".to_string()),
        release_year: Some(2025),
        overview: Some("New Overview".to_string()),
        poster_status: Some(engine::traits::PosterStatus::Remote),
        imdb_id: None,
        tvdb_id: None,
        metadata_status: Some(engine::traits::ShowSyncStatus::Completed),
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

    assert!(store.mark_posters_cached(&["show1".into()]).await.is_ok());
    assert!(store.mark_posters_uncached(&["show1".into()]).await.is_ok());

    let missing_meta = store.get_shows_missing_metadata(10).await.unwrap();
    assert_eq!(missing_meta.len(), 1);

    let needing_hydration = store.get_shows_needing_hydration(10).await.unwrap();
    assert_eq!(needing_hydration.len(), 1);

    let artwork = store.get_shows_needing_artwork_cache(10).await.unwrap();
    assert!(artwork.is_empty());

    assert!(store.mark_backdrop_cached("show1").await.is_ok());
    assert!(store.mark_backdrop_unavailable("show1").await.is_ok());
    assert_eq!(store.get_show_id_by_imdb("tt123456").await.unwrap(), None);
    assert_eq!(store.get_raw_backdrop_url("show1").await.unwrap(), None);
}

struct MinimalCatalogEnricher;

#[async_trait]
impl CatalogEnricher for MinimalCatalogEnricher {
    async fn enrich_query(
        &self,
        _query: &str,
        _store: Arc<dyn CatalogStore>,
        _image_store: Arc<dyn ImageCacheStore>,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn test_catalog_enricher_default_methods() {
    let enricher = MinimalCatalogEnricher;
    let catalog = MinimalCatalogStore {
        shows: HashMap::new(),
    };
    let mock_img = engine::cache::MockImageStore::new();

    let meta_outcome = enricher.prefetch_metadata(&catalog, 10).await.unwrap();
    assert_eq!(meta_outcome.shows_enriched, 0);

    let img_outcome = enricher
        .cache_remote_images(&catalog, &mock_img, 10)
        .await
        .unwrap();
    assert_eq!(img_outcome.shows_enriched, 0);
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

#[test]
fn test_sync_status_and_poster_status_conversions() {
    use engine::traits::{PosterStatus, ShowSyncStatus};

    assert_eq!(ShowSyncStatus::Pending.as_db_value(), 0);
    assert_eq!(ShowSyncStatus::Completed.as_db_value(), 1);
    assert_eq!(ShowSyncStatus::Unavailable.as_db_value(), 2);
    assert_eq!(ShowSyncStatus::from_db_value(0), ShowSyncStatus::Pending);
    assert_eq!(ShowSyncStatus::from_db_value(1), ShowSyncStatus::Completed);
    assert_eq!(
        ShowSyncStatus::from_db_value(2),
        ShowSyncStatus::Unavailable
    );
    assert_eq!(ShowSyncStatus::from_db_value(99), ShowSyncStatus::Pending);

    assert_eq!(PosterStatus::Remote.as_db_value(), 0);
    assert_eq!(PosterStatus::Cached.as_db_value(), 1);
    assert_eq!(PosterStatus::Unavailable.as_db_value(), 2);
    assert_eq!(PosterStatus::from_db_value(0), PosterStatus::Remote);
    assert_eq!(PosterStatus::from_db_value(1), PosterStatus::Cached);
    assert_eq!(PosterStatus::from_db_value(2), PosterStatus::Unavailable);
    assert_eq!(PosterStatus::from_db_value(99), PosterStatus::Remote);

    assert_eq!(
        ShowSyncStatus::from(PosterStatus::Remote),
        ShowSyncStatus::Pending
    );
    assert_eq!(
        ShowSyncStatus::from(PosterStatus::Cached),
        ShowSyncStatus::Completed
    );
    assert_eq!(
        ShowSyncStatus::from(PosterStatus::Unavailable),
        ShowSyncStatus::Unavailable
    );

    assert_eq!(
        PosterStatus::from(ShowSyncStatus::Pending),
        PosterStatus::Remote
    );
    assert_eq!(
        PosterStatus::from(ShowSyncStatus::Completed),
        PosterStatus::Cached
    );
    assert_eq!(
        PosterStatus::from(ShowSyncStatus::Unavailable),
        PosterStatus::Unavailable
    );

    use shared::models::EpisodeSyncStatus;
    assert_eq!(
        ShowSyncStatus::from(EpisodeSyncStatus::Pending),
        ShowSyncStatus::Pending
    );
    assert_eq!(
        ShowSyncStatus::from(EpisodeSyncStatus::Completed),
        ShowSyncStatus::Completed
    );
    assert_eq!(
        ShowSyncStatus::from(EpisodeSyncStatus::Unavailable),
        ShowSyncStatus::Unavailable
    );

    assert_eq!(
        EpisodeSyncStatus::from(ShowSyncStatus::Pending),
        EpisodeSyncStatus::Pending
    );
    assert_eq!(
        EpisodeSyncStatus::from(ShowSyncStatus::Completed),
        EpisodeSyncStatus::Completed
    );
    assert_eq!(
        EpisodeSyncStatus::from(ShowSyncStatus::Unavailable),
        EpisodeSyncStatus::Unavailable
    );

    assert_eq!(PosterStatus::Remote.as_db_value(), 0);
    assert_eq!(PosterStatus::Cached.as_db_value(), 1);
    assert_eq!(PosterStatus::Unavailable.as_db_value(), 2);
    assert_eq!(PosterStatus::from_db_value(0), PosterStatus::Remote);
    assert_eq!(PosterStatus::from_db_value(1), PosterStatus::Cached);
    assert_eq!(PosterStatus::from_db_value(2), PosterStatus::Unavailable);
    assert_eq!(PosterStatus::from_db_value(999), PosterStatus::Remote);

    assert_eq!(ShowSyncStatus::Pending.as_db_value(), 0);
    assert_eq!(ShowSyncStatus::Completed.as_db_value(), 1);
    assert_eq!(ShowSyncStatus::Unavailable.as_db_value(), 2);
    assert_eq!(ShowSyncStatus::from_db_value(0), ShowSyncStatus::Pending);
    assert_eq!(ShowSyncStatus::from_db_value(1), ShowSyncStatus::Completed);
    assert_eq!(
        ShowSyncStatus::from_db_value(2),
        ShowSyncStatus::Unavailable
    );
    assert_eq!(ShowSyncStatus::from_db_value(999), ShowSyncStatus::Pending);

    let artwork_target = engine::traits::ShowArtworkTarget {
        id: "show1".into(),
        poster_url: Some("url".into()),
        poster_status: 1,
        backdrop_url: Some("bd".into()),
        backdrop_status: 1,
    };
    assert_eq!(artwork_target.clone(), artwork_target);
    let def_artwork = engine::traits::ShowArtworkTarget::default();
    assert_eq!(def_artwork.id, "");
}

struct MinimalImageCacheStore;

#[async_trait]
impl ImageCacheStore for MinimalImageCacheStore {
    async fn get_poster_bytes(&self, _filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        Ok(None)
    }

    async fn save_poster_bytes(
        &self,
        _filename: &str,
        _data: &[u8],
    ) -> Result<String, EngineError> {
        Ok(String::new())
    }

    async fn has_poster(&self, _filename: &str) -> Result<bool, EngineError> {
        Ok(false)
    }
}

#[tokio::test]
async fn test_image_cache_store_default_methods() {
    let store = MinimalImageCacheStore;
    assert_eq!(store.get_backdrop_bytes("file.jpg").await.unwrap(), None);
    assert_eq!(
        store
            .save_backdrop_bytes("file.jpg", b"bytes")
            .await
            .unwrap(),
        ""
    );
    assert!(!store.has_backdrop("file.jpg").await.unwrap());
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
