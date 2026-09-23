use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;

pub use crate::state::ImageState;

/// Serves cached poster images from local disk.
///
/// WHEN GET `/api/v1/images/posters/{filename}` is requested:
/// - Fetches image bytes from `ImageCacheStore::get_poster_bytes`.
/// - If found, returns 200 OK with `image/jpeg` (or guessed mime type) and Cache-Control header.
/// - If not found, returns 404 NOT_FOUND.
/// - If error, returns 500 INTERNAL_SERVER_ERROR.
pub async fn get_poster_image_handler(
    State(state): State<ImageState>,
    Path(filename): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    match state.image_store.get_poster_bytes(&filename).await {
        Ok(Some(bytes)) => {
            let mime = mime_guess::from_path(&filename)
                .first_raw()
                .unwrap_or("image/jpeg");

            let mut headers = HeaderMap::new();
            if let Ok(content_type) = HeaderValue::from_str(mime) {
                headers.insert(CONTENT_TYPE, content_type);
            }
            headers.insert(
                CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=86400"),
            );

            Ok((StatusCode::OK, headers, bytes))
        }
        Ok(None) => Err((StatusCode::NOT_FOUND, "Poster image not found".to_string())),
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve poster image: {error}"),
        )),
    }
}

pub use get_poster_image_handler as get_poster_handler;
