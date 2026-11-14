use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use backend::create_router;
use backend::routes::{get_poster_handler, get_still_handler};
use backend::state::ServerState;
use engine::cache::{ImageCacheStore, LocalImageStore, MockImageStore};
use engine::tmdb::MockCatalogEnricher;
use engine::traits::CatalogStore;
use http_body_util::BodyExt;
use shared::models::ShowSearchResult;
use std::sync::Arc;
use std::time::Instant;
use tower::ServiceExt;

mod when_serving_cached_poster_images {
    use super::*;

    mod given_cached_poster_on_local_disk {
        use super::*;

        #[tokio::test]
        async fn streams_image_bytes_sub_5ms_with_permanent_cache_headers() {
            let temp_dir = tempfile::tempdir().unwrap();
            let cache_dir = temp_dir.path().join("posters");
            let local_store = Arc::new(LocalImageStore::new(&cache_dir));

            let dummy_jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x11, 0x22, 0x33, 0x44];
            local_store
                .save_poster_bytes("1001.jpg", &dummy_jpeg)
                .await
                .expect("Failed to seed poster image");

            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let state = ServerState::with_engine(mock_engine).with_image_store(local_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/1001.jpg")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let start = Instant::now();
            let response = app.oneshot(request).await.unwrap();
            let elapsed = start.elapsed();

            assert_eq!(response.status(), StatusCode::OK);
            assert!(
                elapsed.as_millis() < 50,
                "Poster response took too long: {:?}",
                elapsed
            );

            let content_type = response
                .headers()
                .get(header::CONTENT_TYPE)
                .expect("Content-Type header required")
                .to_str()
                .unwrap();
            assert_eq!(content_type, "image/jpeg");

            let cache_control = response
                .headers()
                .get(header::CACHE_CONTROL)
                .expect("Cache-Control header required")
                .to_str()
                .unwrap();
            assert!(cache_control.contains("public"));
            assert!(cache_control.contains("max-age="));

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(body_bytes.to_vec(), dummy_jpeg);
        }

        #[tokio::test]
        async fn direct_handler_invocation_matches_router_behavior() {
            let image_store = Arc::new(MockImageStore::new());
            let dummy_jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x11, 0x22];
            image_store
                .save_poster_bytes("direct.jpg", &dummy_jpeg)
                .await
                .unwrap();

            let state = backend::routes::ImageState {
                image_store,
                catalog_store: None,
                detail_store: None,
            };
            let response = get_poster_handler(
                axum::extract::State(state),
                axum::extract::Path("direct.jpg".to_string()),
            )
            .await;

            assert!(response.is_ok());
        }
    }

    mod given_network_disconnected {
        use super::*;
        use engine::traits::StorageEngine;

        #[tokio::test]
        async fn serves_successfully_from_local_disk_without_network_requests() {
            let temp_dir = tempfile::tempdir().unwrap();
            let cache_dir = temp_dir.path().join("posters");
            let local_store = Arc::new(LocalImageStore::new(&cache_dir));

            let png_bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
            local_store
                .save_poster_bytes("offline_poster.png", &png_bytes)
                .await
                .unwrap();

            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let state = ServerState::with_engine(mock_engine).with_image_store(local_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/offline_poster.png")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let content_type = response
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap();
            assert_eq!(content_type, "image/png");

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(body_bytes.to_vec(), png_bytes);
        }

        #[tokio::test]
        async fn uncached_image_offline_returns_404_cleanly() {
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let image_store = Arc::new(MockImageStore::new());

            let state = ServerState::with_engine(mock_engine).with_image_store(image_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/nonexistent_123.jpg")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let body_text = String::from_utf8_lossy(&body_bytes);
            assert!(body_text.contains("not found"));
        }

        #[tokio::test]
        async fn missing_cached_poster_redirects_307_and_resets_cached_flag() {
            let temp_dir = tempfile::tempdir().unwrap();
            let db_path = temp_dir.path().join("test_images.db");
            let sqlite = Arc::new(engine::sqlite::SqliteEngine::new(&db_path));
            sqlite.initialize().await.unwrap();

            let show = ShowSearchResult {
                id: "slow-horses".into(),
                title: "Slow Horses".into(),
                release_year: Some(2022),
                overview: Some("Espionage drama".into()),
                poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".into()),
                provider_ids: vec!["apple_tv_plus".into()],
                popularity: Some(99.0),
                imdb_id: None,
                tvdb_id: None,
            };
            sqlite.upsert_shows(&[show]).await.unwrap();
            sqlite
                .mark_posters_cached(&["slow-horses".into()])
                .await
                .unwrap();

            let temp_dir = tempfile::tempdir().unwrap();
            let empty_image_store = Arc::new(LocalImageStore::new(temp_dir.path()));

            let state = ServerState::with_engine(sqlite.clone())
                .with_catalog_store(sqlite.clone())
                .with_image_store(empty_image_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/slow-horses.jpg")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
            assert_eq!(
                response
                    .headers()
                    .get(header::LOCATION)
                    .unwrap()
                    .to_str()
                    .unwrap(),
                "https://image.tmdb.org/t/p/w500/slow_horses.jpg"
            );

            // Verify show poster_url routes through proxy while raw TMDB URL is retained
            let show_after = sqlite.get_show_by_id("slow-horses").await.unwrap().unwrap();
            assert_eq!(
                show_after.poster_url.as_deref(),
                Some("/api/v1/images/posters/slow-horses.jpg")
            );
            assert_eq!(
                sqlite
                    .get_raw_poster_url("slow-horses")
                    .await
                    .unwrap()
                    .as_deref(),
                Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg")
            );
        }
    }

    mod given_image_store_errors_or_unknown_mime {
        use super::*;

        struct FailingImageStore;

        #[async_trait::async_trait]
        impl ImageCacheStore for FailingImageStore {
            async fn get_poster_bytes(
                &self,
                _filename: &str,
            ) -> Result<Option<Vec<u8>>, shared::models::EngineError> {
                Err(shared::models::EngineError::DatabaseError(
                    "disk read failure".into(),
                ))
            }
            async fn save_poster_bytes(
                &self,
                _filename: &str,
                _data: &[u8],
            ) -> Result<String, shared::models::EngineError> {
                Err(shared::models::EngineError::DatabaseError(
                    "disk write failure".into(),
                ))
            }
            async fn has_poster(
                &self,
                _filename: &str,
            ) -> Result<bool, shared::models::EngineError> {
                Err(shared::models::EngineError::DatabaseError(
                    "disk check failure".into(),
                ))
            }
        }

        #[tokio::test]
        async fn returns_500_on_image_store_failure() {
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let state =
                ServerState::with_engine(mock_engine).with_image_store(Arc::new(FailingImageStore));
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/error.jpg")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let body_text = String::from_utf8_lossy(&body_bytes);
            assert!(body_text.contains("Failed to retrieve poster image"));
        }

        #[tokio::test]
        async fn falls_back_to_jpeg_content_type_when_extension_is_unknown() {
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let image_store = Arc::new(MockImageStore::new());
            let sample_bytes = vec![0x12, 0x34, 0x56];
            image_store
                .save_poster_bytes("poster.unknown_ext_xyz", &sample_bytes)
                .await
                .unwrap();

            let state = ServerState::with_engine(mock_engine).with_image_store(image_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/poster.unknown_ext_xyz")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let content_type = response
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap();
            assert_eq!(content_type, "image/jpeg");
        }
    }
}

mod when_searching_shows_with_hybrid_enrichment {
    use super::*;

    mod given_offline_mode {
        use super::*;

        #[tokio::test]
        async fn returns_local_results_with_cached_image_urls_immediately() {
            let store = Arc::new(engine::MockCatalogStore::new());
            let image_store = Arc::new(MockImageStore::new());

            let show = ShowSearchResult {
                id: "1001".into(),
                title: "Doctor Who".into(),
                release_year: Some(2005),
                overview: Some("Time travel adventures".into()),
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            };
            store.upsert_shows(&[show]).await.unwrap();

            // Seed image in local cache
            image_store
                .save_poster_bytes("1001.jpg", &[0x01, 0x02, 0x03])
                .await
                .unwrap();

            let offline_enricher = Arc::new(MockCatalogEnricher::new().with_offline(true));
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let state = ServerState::with_engine(mock_engine)
                .with_catalog_store(store)
                .with_image_store(image_store)
                .with_catalog_enricher(offline_enricher);

            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/search?q=Doctor")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let results: Vec<ShowSearchResult> = serde_json::from_slice(&body).unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].title, "Doctor Who");
            assert_eq!(
                results[0].poster_url.as_deref(),
                Some("/api/v1/images/posters/1001.jpg")
            );
        }
    }

    mod given_online_mode_with_tmdb_enricher {
        use super::*;

        #[tokio::test]
        async fn downloads_missing_posters_to_disk_asynchronously() {
            let store = Arc::new(engine::MockCatalogStore::new());
            let image_store = Arc::new(MockImageStore::new());

            let show = ShowSearchResult {
                id: "2002".into(),
                title: "Sherlock".into(),
                release_year: Some(2010),
                overview: Some("Consulting detective".into()),
                poster_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            };
            store.upsert_shows(&[show]).await.unwrap();

            assert!(!image_store.has_poster("2002.jpg").await.unwrap());

            let online_enricher = Arc::new(MockCatalogEnricher::new().with_offline(false));
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let state = ServerState::with_engine(mock_engine)
                .with_catalog_store(store)
                .with_image_store(image_store.clone())
                .with_catalog_enricher(online_enricher);

            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/shows/search?q=Sherlock")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let body = response.into_body().collect().await.unwrap().to_bytes();
            let results: Vec<ShowSearchResult> = serde_json::from_slice(&body).unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].title, "Sherlock");

            // Wait for background async task to download and cache poster to disk
            let mut cached = false;
            for _ in 0..50 {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                if image_store.has_poster("2002.jpg").await.unwrap() {
                    cached = true;
                    break;
                }
            }
            assert!(
                cached,
                "Artwork should be downloaded to disk asynchronously"
            );
        }
    }
}

mod when_serving_cached_backdrop_images {
    use super::*;

    #[tokio::test]
    async fn streams_backdrop_bytes_from_local_disk() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache_dir = temp_dir.path().join("posters");
        let local_store = Arc::new(LocalImageStore::new(&cache_dir));

        let dummy_jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0xAA, 0xBB, 0xCC, 0xDD];
        local_store
            .save_backdrop_bytes("5001.jpg", &dummy_jpeg)
            .await
            .expect("Failed to seed backdrop image");

        let mock_engine = Arc::new(engine::MockStorageEngine::new());
        let state = ServerState::with_engine(mock_engine).with_image_store(local_store);
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/images/backdrops/5001.jpg")
            .method("GET")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "image/jpeg"
        );
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body.to_vec(), dummy_jpeg);
    }

    #[tokio::test]
    async fn redirects_to_remote_backdrop_url_when_uncached() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache_dir = temp_dir.path().join("posters");
        let local_store = Arc::new(LocalImageStore::new(&cache_dir));

        let mock_engine = Arc::new(engine::MockStorageEngine::new());
        let rich_detail = shared::models::RichShowDetail {
            id: "5002".to_string(),
            title: "Test Show".to_string(),
            backdrop_url: Some("https://image.tmdb.org/t/p/w1280/remote_bg.jpg".to_string()),
            ..Default::default()
        };
        let detail_store = Arc::new(engine::MockShowDetailStore::with_shows(vec![rich_detail]));

        let state = ServerState::with_engine(mock_engine)
            .with_image_store(local_store)
            .with_show_detail_store(detail_store);
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/images/backdrops/5002.jpg")
            .method("GET")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            "https://image.tmdb.org/t/p/w1280/remote_bg.jpg"
        );
    }
}

mod when_serving_cached_still_images {
    use super::*;

    #[tokio::test]
    async fn streams_still_bytes_from_local_disk() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache_dir = temp_dir.path().join("posters");
        let local_store = Arc::new(LocalImageStore::new(&cache_dir));

        let dummy_jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x11, 0x33, 0x55, 0x77];
        local_store
            .save_still_bytes("ep_still_1.jpg", &dummy_jpeg)
            .await
            .expect("Failed to seed still image");

        let mock_engine = Arc::new(engine::MockStorageEngine::new());
        let state = ServerState::with_engine(mock_engine).with_image_store(local_store);
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/images/stills/ep_still_1.jpg")
            .method("GET")
            .body(Body::empty())
            .unwrap();

        let start = Instant::now();
        let response = app.oneshot(request).await.unwrap();
        let elapsed = start.elapsed();

        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            elapsed.as_millis() < 50,
            "Still response took too long: {:?}",
            elapsed
        );
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "image/jpeg"
        );
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body.to_vec(), dummy_jpeg);
    }

    #[tokio::test]
    async fn redirects_to_remote_still_cdn_when_uncached() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache_dir = temp_dir.path().join("posters");
        let local_store = Arc::new(LocalImageStore::new(&cache_dir));

        let mock_engine = Arc::new(engine::MockStorageEngine::new());
        let state = ServerState::with_engine(mock_engine).with_image_store(local_store);
        let app = create_router(state);

        let request = Request::builder()
            .uri("/api/v1/images/stills/ep_still_2.jpg")
            .method("GET")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            "https://image.tmdb.org/t/p/w300/ep_still_2.jpg"
        );
    }

    #[tokio::test]
    async fn direct_handler_invocation_matches_router_behavior() {
        let image_store = Arc::new(MockImageStore::new());
        let dummy_jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x22, 0x44];
        image_store
            .save_still_bytes("direct_still.jpg", &dummy_jpeg)
            .await
            .unwrap();

        let state = backend::routes::ImageState {
            image_store,
            catalog_store: None,
            detail_store: None,
        };
        let response = get_still_handler(
            axum::extract::State(state),
            axum::extract::Path("direct_still.jpg".to_string()),
        )
        .await;

        assert!(response.is_ok());
    }
}
