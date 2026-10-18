use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use shared::models::ShowSearchResult;

pub use crate::state::CatalogState;

/// Query parameters for show search.
#[derive(Debug, Default, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

/// Query parameters for catalog synchronization.
#[derive(Debug, Default, Deserialize)]
pub struct SyncQuery {
    #[serde(default)]
    pub force: bool,
}

pub use shared::models::{CatalogStatusResponse, SyncResponse};

/// Searches the show catalog by query string via FTS5 index.
///
/// WHEN GET `/api/v1/shows/search?q=query` is requested:
/// - If `q` is non-empty, queries `CatalogStore::search_shows`.
/// - If `q` is empty or missing, returns an empty array with 200 OK.
pub async fn search_shows_handler(
    State(state): State<CatalogState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<ShowSearchResult>>, (StatusCode, String)> {
    let search_query = query.q.as_deref().unwrap_or("").trim();
    if search_query.len() < 2 {
        return Ok(Json(Vec::new()));
    }

    match state
        .catalog_enricher
        .enrich_query(
            search_query,
            state.catalog_store.clone(),
            state.image_store.clone(),
        )
        .await
    {
        Ok(results) => Ok(Json(results)),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to search shows: {error}"),
        )),
    }
}

/// Alias for `search_shows_handler`.
pub use search_shows_handler as search_handler;

/// Retrieves a single show by its unique identifier.
///
/// WHEN GET `/api/v1/shows/{id}` is requested:
/// - Queries `CatalogStore::get_show_by_id`.
/// - Returns 200 OK with `ShowSearchResult` if found.
/// - Returns 404 NOT FOUND if show is not present.
pub async fn get_show_handler(
    State(state): State<CatalogState>,
    Path(id): Path<String>,
) -> Result<Json<ShowSearchResult>, (StatusCode, String)> {
    match state.catalog_store.get_show_by_id(&id).await {
        Ok(Some(show)) => Ok(Json(show)),
        Ok(None) => Err((StatusCode::NOT_FOUND, format!("Show not found: {id}"))),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve show: {error}"),
        )),
    }
}

/// Retrieves the current catalog statistics and synchronization metadata.
///
/// WHEN GET `/api/v1/catalog/status` is requested:
/// - Fetches `CatalogStats` and `CatalogSyncMetadata` from `CatalogStore`.
/// - Returns 200 OK with `CatalogStatusResponse`.
pub async fn get_catalog_status_handler(
    State(state): State<CatalogState>,
) -> Result<Json<CatalogStatusResponse>, (StatusCode, String)> {
    let stats = state
        .catalog_store
        .get_catalog_stats()
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve catalog stats: {error}"),
            )
        })?;

    let sync_metadata = state
        .catalog_store
        .get_sync_metadata()
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve sync metadata: {error}"),
            )
        })?;

    let is_syncing = state.tmdb_seeder.is_syncing();

    Ok(Json(CatalogStatusResponse {
        total_shows: stats.total_shows,
        last_synced_at: stats.last_synced_at.clone(),
        sync_metadata,
        pending_updates: stats.pending_updates,
        stats,
        is_syncing,
    }))
}

/// Alias for `get_catalog_status_handler`.
pub use get_catalog_status_handler as catalog_status_handler;

/// Triggers manual catalog synchronization with TMDB cumulative snapshot.
///
/// WHEN POST `/api/v1/catalog/sync?force=true` is requested:
/// - Invokes `TmdbSeeder::sync_catalog` with the specified `force` flag.
/// - Returns 200 OK with `SyncResponse`.
pub async fn sync_catalog_handler(
    State(state): State<CatalogState>,
    Query(query): Query<SyncQuery>,
) -> Result<Json<SyncResponse>, (StatusCode, String)> {
    if state.tmdb_seeder.is_syncing() {
        return Err((
            StatusCode::CONFLICT,
            "Catalog synchronization already in progress".to_string(),
        ));
    }

    match state
        .tmdb_seeder
        .sync_catalog(&*state.catalog_store, query.force)
        .await
    {
        Ok(outcome) => Ok(Json(SyncResponse {
            status: "ok".to_string(),
            outcome,
        })),
        Err(shared::models::EngineError::Conflict(msg)) => Err((StatusCode::CONFLICT, msg)),
        Err(error) => {
            let err_msg = error.to_string();
            if err_msg.contains("already in progress") {
                Err((StatusCode::CONFLICT, err_msg))
            } else {
                Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to synchronize catalog: {error}"),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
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

        async fn set_sync_metadata(
            &self,
            _metadata: &CatalogSyncMetadata,
        ) -> Result<(), EngineError> {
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

    fn test_catalog_state(
        store: Arc<dyn CatalogStore>,
        seeder: Arc<dyn TmdbSeeder>,
    ) -> CatalogState {
        CatalogState {
            catalog_store: store,
            tmdb_seeder: seeder,
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            image_store: Arc::new(engine::MockImageStore::new()),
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

                let res =
                    sync_catalog_handler(State(state), Query(SyncQuery { force: true })).await;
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

                let res =
                    sync_catalog_handler(State(state), Query(SyncQuery { force: false })).await;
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
}
