use super::*;
use engine::{CatalogStore, MockCatalogStore, MockTmdbSeeder, TmdbSeeder};
use shared::models::{CatalogStats, CatalogSyncMetadata, EngineError, SyncOutcome};
use std::sync::Arc;

struct FailingCatalogStore;

#[async_trait::async_trait]
impl CatalogStore for FailingCatalogStore {
    async fn search_shows(&self, _query: &str) -> Result<Vec<ShowSearchResult>, EngineError> {
        Err(EngineError::DatabaseError("search disk failure".into()))
    }

    async fn upsert_shows(&self, _shows: &[ShowSearchResult]) -> Result<(), EngineError> {
        Ok(())
    }

    async fn get_catalog_stats(&self) -> Result<CatalogStats, EngineError> {
        Err(EngineError::DatabaseError("stats disk failure".into()))
    }

    async fn get_sync_metadata(&self) -> Result<Option<CatalogSyncMetadata>, EngineError> {
        Err(EngineError::DatabaseError("meta disk failure".into()))
    }

    async fn set_sync_metadata(&self, _metadata: &CatalogSyncMetadata) -> Result<(), EngineError> {
        Ok(())
    }

    async fn get_unhydrated_popular_shows(
        &self,
        _limit: usize,
    ) -> Result<Vec<String>, EngineError> {
        Err(EngineError::DatabaseError("unhydrated disk failure".into()))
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
        Err(EngineError::DatabaseError(
            "update metadata disk failure".into(),
        ))
    }

    async fn get_show_by_id(&self, _id: &str) -> Result<Option<ShowSearchResult>, EngineError> {
        Err(EngineError::DatabaseError("get_show disk failure".into()))
    }
}

struct FailingSeeder;

#[async_trait::async_trait]
impl TmdbSeeder for FailingSeeder {
    async fn sync_catalog(
        &self,
        _store: &dyn CatalogStore,
        _force: bool,
    ) -> Result<SyncOutcome, EngineError> {
        Err(EngineError::ConnectionFailed(
            "upstream seeder error".into(),
        ))
    }
}

fn test_catalog_state(store: Arc<dyn CatalogStore>, seeder: Arc<dyn TmdbSeeder>) -> CatalogState {
    CatalogState {
        catalog_store: store,
        tmdb_seeder: seeder,
        catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
        image_store: Arc::new(engine::MockImageStore::new()),
        coordinator: None,
        stats_cache: Arc::new(tokio::sync::RwLock::new(None)),
    }
}

mod when_searching_shows {
    use super::*;

    mod given_empty_query {
        use super::*;

        #[tokio::test]
        async fn returns_empty_vector_without_querying_store() {
            let state = test_catalog_state(
                Arc::new(MockCatalogStore::new()),
                Arc::new(MockTmdbSeeder::new()),
            );

            let res = search_shows_handler(State(state), Query(SearchQuery { q: None })).await;
            assert!(res.is_ok());
            assert!(res.unwrap().0.is_empty());

            let res_empty_str = search_shows_handler(
                State(test_catalog_state(
                    Arc::new(MockCatalogStore::new()),
                    Arc::new(MockTmdbSeeder::new()),
                )),
                Query(SearchQuery {
                    q: Some("   ".into()),
                }),
            )
            .await;
            assert!(res_empty_str.is_ok());
            assert!(res_empty_str.unwrap().0.is_empty());
        }
    }

    mod given_matching_shows {
        use super::*;

        #[tokio::test]
        async fn returns_matching_results() {
            let store = Arc::new(MockCatalogStore::new());
            let shows = vec![ShowSearchResult {
                id: "show_1".into(),
                title: "Line of Duty".into(),
                release_year: Some(2012),
                overview: Some("Police corruption unit".into()),
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            }];
            store.upsert_shows(&shows).await.unwrap();

            let state = test_catalog_state(store, Arc::new(MockTmdbSeeder::new()));

            let res = search_shows_handler(
                State(state),
                Query(SearchQuery {
                    q: Some("Duty".into()),
                }),
            )
            .await;
            assert!(res.is_ok());
            let results = res.unwrap().0;
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].title, "Line of Duty");
        }

        #[tokio::test]
        async fn returns_matching_results_for_single_character_query_v() {
            let store = Arc::new(MockCatalogStore::new());
            let shows = vec![ShowSearchResult {
                id: "show_v".into(),
                title: "V".into(),
                release_year: Some(1983),
                overview: Some("Visitors from another world".into()),
                poster_url: None,
                provider_ids: vec!["itvx".into()],
                popularity: Some(15.0),
                imdb_id: None,
                tvdb_id: None,
            }];
            store.upsert_shows(&shows).await.unwrap();

            let state = test_catalog_state(store, Arc::new(MockTmdbSeeder::new()));

            let res = search_shows_handler(
                State(state),
                Query(SearchQuery {
                    q: Some("V".into()),
                }),
            )
            .await;

            assert!(res.is_ok());
            let Json(results) = res.unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].id, "show_v");
            assert_eq!(results[0].title, "V");
        }
    }

    mod given_failing_catalog_store {
        use super::*;

        #[tokio::test]
        async fn returns_500_on_store_failure() {
            let state = test_catalog_state(
                Arc::new(FailingCatalogStore),
                Arc::new(MockTmdbSeeder::new()),
            );

            let res = search_shows_handler(
                State(state),
                Query(SearchQuery {
                    q: Some("test".into()),
                }),
            )
            .await;
            assert!(res.is_err());
            let (status, msg) = res.unwrap_err();
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert!(msg.contains("search disk failure"));
        }
    }
}

mod when_getting_catalog_status {
    use super::*;

    mod given_populated_catalog {
        use super::*;

        #[tokio::test]
        async fn returns_status_with_stats_and_metadata() {
            let store = Arc::new(MockCatalogStore::new());
            let shows = vec![ShowSearchResult {
                id: "show_1".into(),
                title: "Doctor Who".into(),
                release_year: Some(2005),
                overview: None,
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            }];
            store.upsert_shows(&shows).await.unwrap();

            let metadata = CatalogSyncMetadata {
                last_synced_at: "2026-09-16T10:00:00Z".into(),
                outcome: SyncOutcome::Success,
                total_synced: 1,
            };
            store.set_sync_metadata(&metadata).await.unwrap();

            let state = test_catalog_state(store, Arc::new(MockTmdbSeeder::new()));

            let res = get_catalog_status_handler(State(state)).await;
            assert!(res.is_ok());
            let response = res.unwrap().0;
            assert_eq!(response.total_shows, 1);
            assert_eq!(
                response.last_synced_at.as_deref(),
                Some("2026-09-16T10:00:00Z")
            );
            assert!(response.sync_metadata.is_some());
            assert_eq!(response.stats.total_shows, 1);
        }
    }

    mod given_failing_catalog_store {
        use super::*;

        #[tokio::test]
        async fn returns_500_on_stats_failure() {
            let state = test_catalog_state(
                Arc::new(FailingCatalogStore),
                Arc::new(MockTmdbSeeder::new()),
            );

            let res = get_catalog_status_handler(State(state)).await;
            assert!(res.is_err());
            let (status, msg) = res.unwrap_err();
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert!(msg.contains("stats disk failure"));
        }
    }
}

mod when_syncing_catalog {
    use super::*;

    mod given_successful_sync {
        use super::*;

        #[tokio::test]
        async fn returns_ok_with_outcome() {
            let seeder = Arc::new(MockTmdbSeeder::new().with_outcome(SyncOutcome::Success));
            let state = test_catalog_state(Arc::new(MockCatalogStore::new()), seeder);

            let res = sync_catalog_handler(State(state), Query(SyncQuery { force: true })).await;
            assert!(res.is_ok());
            let val = res.unwrap().0;
            assert_eq!(val.status, "ok");
            assert_eq!(val.outcome, SyncOutcome::Success);
        }
    }

    mod given_failing_seeder {
        use super::*;

        #[tokio::test]
        async fn returns_500_on_seeder_failure() {
            let state =
                test_catalog_state(Arc::new(MockCatalogStore::new()), Arc::new(FailingSeeder));

            let res = sync_catalog_handler(State(state), Query(SyncQuery { force: false })).await;
            assert!(res.is_err());
            let (status, msg) = res.unwrap_err();
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert!(msg.contains("upstream seeder error"));
        }
    }
}

mod when_getting_show_by_id {
    use super::*;

    #[tokio::test]
    async fn returns_ok_when_show_exists() {
        let store = Arc::new(MockCatalogStore::new());
        store
            .upsert_shows(&[ShowSearchResult {
                id: "slow-horses".into(),
                title: "Slow Horses".into(),
                release_year: Some(2022),
                overview: Some("British espionage drama".into()),
                poster_url: Some("/poster.jpg".into()),
                provider_ids: vec!["apple_tv_plus".into()],
                popularity: Some(99.0),
                imdb_id: None,
                tvdb_id: None,
            }])
            .await
            .unwrap();
        let state = test_catalog_state(store, Arc::new(MockTmdbSeeder::new()));

        let res = get_show_handler(State(state), Path("slow-horses".into())).await;
        assert!(res.is_ok());
        let show = res.unwrap().0;
        assert_eq!(show.id, "slow-horses");
        assert_eq!(show.title, "Slow Horses");
        assert_eq!(show.release_year, Some(2022));
    }

    #[tokio::test]
    async fn returns_404_when_show_missing() {
        let state = test_catalog_state(
            Arc::new(MockCatalogStore::new()),
            Arc::new(MockTmdbSeeder::new()),
        );
        let res = get_show_handler(State(state), Path("unknown-id".into())).await;
        assert!(res.is_err());
        let (status, msg) = res.unwrap_err();
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(msg.contains("Show not found"));
    }

    #[tokio::test]
    async fn returns_500_on_store_failure() {
        let state = test_catalog_state(
            Arc::new(FailingCatalogStore),
            Arc::new(MockTmdbSeeder::new()),
        );
        let res = get_show_handler(State(state), Path("any-id".into())).await;
        assert!(res.is_err());
        let (status, msg) = res.unwrap_err();
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(msg.contains("get_show disk failure"));
    }
}
