use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use backend::create_router;
use backend::state::ServerState;
use engine::cache::MockImageStore;
use http_body_util::BodyExt;
use std::sync::Arc;
use tower::ServiceExt;

mod when_requesting_cached_poster_image {
    use super::*;

    mod given_cached_image_on_disk {
        use super::*;

        #[tokio::test]
        async fn returns_200_ok_with_content_type_and_image_bytes() {
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let image_store = Arc::new(MockImageStore::new());

            let sample_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x11, 0x22, 0x33];
            image_store
                .seed_image("101.jpg", sample_bytes.clone())
                .await;

            let state = ServerState::with_engine(mock_engine).with_image_store(image_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/101.jpg")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);

            let content_type = response
                .headers()
                .get(header::CONTENT_TYPE)
                .expect("Content-Type header should be present")
                .to_str()
                .unwrap();
            assert_eq!(content_type, "image/jpeg");

            let cache_control = response
                .headers()
                .get(header::CACHE_CONTROL)
                .expect("Cache-Control header should be present")
                .to_str()
                .unwrap();
            assert!(cache_control.contains("public"));

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(body_bytes.to_vec(), sample_bytes);
        }

        #[tokio::test]
        async fn returns_correct_mime_type_for_png_extension() {
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let image_store = Arc::new(MockImageStore::new());

            let sample_png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
            image_store
                .seed_image("poster.png", sample_png.clone())
                .await;

            let state = ServerState::with_engine(mock_engine).with_image_store(image_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/poster.png")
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
            assert_eq!(body_bytes.to_vec(), sample_png);
        }
    }

    mod given_nonexistent_poster_image {
        use super::*;

        #[tokio::test]
        async fn returns_404_not_found() {
            let mock_engine = Arc::new(engine::MockStorageEngine::new());
            let image_store = Arc::new(MockImageStore::new());

            let state = ServerState::with_engine(mock_engine).with_image_store(image_store);
            let app = create_router(state);

            let request = Request::builder()
                .uri("/api/v1/images/posters/missing.jpg")
                .method("GET")
                .body(Body::empty())
                .unwrap();

            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);

            let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
            let body_text = String::from_utf8_lossy(&body_bytes);
            assert!(body_text.contains("not found"));
        }
    }
}
