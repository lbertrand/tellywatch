use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use backend::{create_router, spawn_provider_sync_worker, sync_uk_schedule, ServerState};
use engine::shell::MockMetadataProvider;
use engine::traits::{ConfigStore, ScheduleStore, StorageEngine, SubscriptionStore};
use engine::{
    MockConfigStore, MockScheduleProvider, MockTmdbValidator, SqliteEngine, TmdbWatchProvider,
    TvMazeClient,
};
use http_body_util::BodyExt;
use shared::models::{EngineError, ProviderInfo};
use std::sync::Arc;
use tower::ServiceExt;

fn watch_provider(id: u32, name: &str) -> TmdbWatchProvider {
    TmdbWatchProvider {
        provider_id: id,
        provider_name: name.to_string(),
        logo_path: None,
        display_priority: None,
    }
}

async fn sqlite_engine(dir: &tempfile::TempDir) -> Arc<SqliteEngine> {
    let engine = Arc::new(SqliteEngine::new(dir.path().join("t.db")));
    engine.initialize().await.unwrap();
    engine
}

fn router_for(
    engine: Arc<SqliteEngine>,
    config: Arc<MockConfigStore>,
    tmdb: Arc<MockMetadataProvider>,
) -> Router {
    create_router(ServerState::new(
        engine.clone(),
        engine.clone(),
        engine,
        config,
        Arc::new(MockTmdbValidator::new(true)),
        Arc::new(MockScheduleProvider::new()),
        tmdb,
    ))
}

fn post_tmdb_key(uri: &str, key: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::json!({ "api_key": key }).to_string(),
        ))
        .unwrap()
}

async fn subscriptions(app: Router) -> Vec<ProviderInfo> {
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/config/subscriptions")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&body).unwrap()
}

mod when_saving_tmdb_api_key {
    use super::*;

    mod given_configured_region {
        use super::*;

        #[tokio::test]
        async fn then_syncs_providers_for_configured_region() {
            let dir = tempfile::tempdir().unwrap();
            let engine = sqlite_engine(&dir).await;
            let config = Arc::new(MockConfigStore::new().with_region("FR"));
            let tmdb = Arc::new(MockMetadataProvider::with_available_providers(vec![
                watch_provider(381, "Canal+"),
            ]));
            let app = router_for(engine, config.clone(), tmdb.clone());

            let response = app
                .clone()
                .oneshot(post_tmdb_key("/api/v1/config/tmdb", "good_key"))
                .await
                .unwrap();

            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                config.get_tmdb_api_key().await.unwrap().as_deref(),
                Some("good_key")
            );
            assert_eq!(tmdb.requested_regions().await, vec!["FR".to_string()]);
            let providers = subscriptions(app).await;
            let canal = providers
                .iter()
                .find(|p| p.name == "Canal+")
                .expect("TMDB provider must be persisted and visible in subscriptions");
            assert_eq!(canal.provider_type, "dynamic");
            assert!(!canal.is_enabled);
        }
    }

    mod given_provider_sync_failure {
        use super::*;

        #[tokio::test]
        async fn then_key_is_saved_despite_sync_failure() {
            let dir = tempfile::tempdir().unwrap();
            let engine = sqlite_engine(&dir).await;
            let config = Arc::new(MockConfigStore::new());
            let tmdb = Arc::new(MockMetadataProvider::with_error(
                EngineError::ConnectionFailed("offline".into()),
            ));
            let app = router_for(engine, config.clone(), tmdb);

            let response = app
                .oneshot(post_tmdb_key("/api/v1/config/tmdb", "good_key"))
                .await
                .unwrap();

            assert_eq!(response.status(), StatusCode::OK);
            assert!(config.get_tmdb_api_key().await.unwrap().is_some());
        }
    }

    mod given_legacy_config_route {
        use super::*;

        #[tokio::test]
        async fn then_also_syncs_providers() {
            let dir = tempfile::tempdir().unwrap();
            let engine = sqlite_engine(&dir).await;
            let tmdb = Arc::new(MockMetadataProvider::with_available_providers(vec![
                watch_provider(8, "Netflix"),
            ]));
            let app = router_for(engine, Arc::new(MockConfigStore::new()), tmdb.clone());

            let response = app
                .oneshot(post_tmdb_key("/api/v1/config", "good_key"))
                .await
                .unwrap();

            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(tmdb.requested_regions().await, vec!["GB".to_string()]);
        }
    }
}

mod when_starting_provider_sync_worker {
    use super::*;

    mod given_configured_key {
        use super::*;

        #[tokio::test]
        async fn then_refreshes_providers_in_background() {
            let dir = tempfile::tempdir().unwrap();
            let engine = sqlite_engine(&dir).await;
            let config = Arc::new(MockConfigStore::with_key("stored_key").with_region("GB"));
            let tmdb = Arc::new(MockMetadataProvider::with_available_providers(vec![
                watch_provider(8, "Netflix"),
            ]));

            spawn_provider_sync_worker(config, tmdb.clone(), engine.clone())
                .await
                .unwrap();

            assert_eq!(tmdb.requested_regions().await, vec!["GB".to_string()]);
            let providers = engine.get_all_providers("GB").await.unwrap();
            assert!(providers
                .iter()
                .any(|p| p.name == "Netflix UK" || p.name == "Netflix" || p.id == "netflix_uk"));
        }
    }

    mod given_unconfigured_key {
        use super::*;

        #[tokio::test]
        async fn then_does_nothing() {
            let dir = tempfile::tempdir().unwrap();
            let engine = sqlite_engine(&dir).await;
            let tmdb = Arc::new(MockMetadataProvider::new());

            spawn_provider_sync_worker(Arc::new(MockConfigStore::new()), tmdb.clone(), engine)
                .await
                .unwrap();

            assert!(tmdb.requested_regions().await.is_empty());
        }
    }
}

mod when_syncing_tvmaze_schedule {
    use super::*;

    mod given_unseen_network_in_feed {
        use super::*;

        #[tokio::test]
        async fn then_registers_unseen_network_and_persists_episode_without_fk_errors() {
            let dir = tempfile::tempdir().unwrap();
            let engine = sqlite_engine(&dir).await;
            let payload = serde_json::json!([
                {
                    "id": 1, "name": "Ep One", "season": 1, "number": 1,
                    "airdate": "2024-05-11", "airtime": "19:00",
                    "show": { "id": 10, "name": "Show A", "network": { "id": 12, "name": "BBC One" },
                              "webChannel": null, "image": null, "url": null, "officialSite": null }
                },
                {
                    "id": 2, "name": "Ep Two", "season": 1, "number": 2,
                    "airdate": "2024-05-12", "airtime": "20:00",
                    "show": { "id": 11, "name": "Show B", "network": { "id": 9999, "name": "Brand New TV" },
                              "webChannel": null, "image": null, "url": null, "officialSite": null }
                }
            ]);
            let app = Router::new().route(
                "/schedule",
                get(move || {
                    let p = payload.clone();
                    async move { Json(p) }
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });
            let client = TvMazeClient::new().with_base_url(format!("http://{addr}"));

            let synced = sync_uk_schedule(&client, &*engine, &*engine, "GB")
                .await
                .expect("sync must not fail with FK errors");
            server.abort();

            assert_eq!(synced, 2);
            let brand_new = engine
                .get_all_providers("GB")
                .await
                .unwrap()
                .into_iter()
                .find(|p| p.name == "Brand New TV")
                .expect("unmapped network registered as provider");
            assert!(!brand_new.is_enabled);
            assert_eq!(engine.get_filtered_schedule().await.unwrap().len(), 1);

            engine
                .update_subscriptions(std::slice::from_ref(&brand_new.id))
                .await
                .unwrap();
            let visible = engine.get_filtered_schedule().await.unwrap();
            assert_eq!(visible.len(), 1);
            assert_eq!(visible[0].provider_name, "Brand New TV");
        }
    }
}

mod when_syncing_tmdb_providers {
    use super::*;

    mod given_store_and_family_channel_variants {
        use super::*;

        #[tokio::test]
        async fn then_skips_apple_tv_store_and_normalizes_paramount_plus() {
            let dir = tempfile::tempdir().unwrap();
            let engine = sqlite_engine(&dir).await;
            let config = Arc::new(MockConfigStore::new().with_region("GB"));
            let tmdb = Arc::new(MockMetadataProvider::with_available_providers(vec![
                watch_provider(2, "Apple TV Store"),
                watch_provider(582, "Paramount+ Amazon Channel"),
            ]));

            let synced =
                backend::worker::sync_tmdb_providers(&*config, &*tmdb, &*engine, "good_key")
                    .await
                    .unwrap();

            // Apple TV Store is skipped, only Paramount+ is synced
            assert_eq!(synced, 1);

            // ID 582 is attached to paramount_plus
            let resolved = engine
                .find_provider_by_external_id(engine::traits::ExternalProviderSource::Tmdb, "582")
                .await
                .unwrap();
            assert_eq!(resolved, Some("paramount_plus".to_string()));

            // Apple TV Store (ID 2) is NOT ingested
            let resolved_store = engine
                .find_provider_by_external_id(engine::traits::ExternalProviderSource::Tmdb, "2")
                .await
                .unwrap();
            assert_eq!(resolved_store, None);
        }
    }
}
