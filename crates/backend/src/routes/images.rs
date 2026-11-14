use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};

pub use crate::state::ImageState;

/// Serves cached poster images from local disk, or redirects to remote TMDB if not yet cached.
///
/// WHEN GET `/api/v1/images/posters/{filename}` is requested:
/// - If found locally on disk, returns 200 OK with cached image bytes.
/// - If missing locally, checks `catalog_store` for a known remote URL:
///   - If known, redirects with 307 Temporary Redirect to the remote TMDB image URL.
/// - If missing and no remote URL exists, returns 404 NOT_FOUND.
/// - If internal storage error, returns 500 INTERNAL_SERVER_ERROR.
pub async fn get_poster_handler(
    State(state): State<ImageState>,
    Path(filename): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    match state.image_store.get_poster_bytes(&filename).await {
        Ok(Some(bytes)) => Ok(serve_image_bytes(&filename, bytes)),
        Ok(None) => {
            if let Some(ref catalog_store) = state.catalog_store {
                let id = filename
                    .trim_end_matches(".jpg")
                    .trim_end_matches(".jpeg")
                    .trim_end_matches(".png")
                    .trim_end_matches(".webp");

                if let Ok(Some(remote_url)) = catalog_store.get_raw_poster_url(id).await {
                    if remote_url.starts_with("http://") || remote_url.starts_with("https://") {
                        let _ = catalog_store.mark_posters_uncached(&[id.to_string()]).await;
                        return Ok(image_redirect_response(&remote_url));
                    }
                }
            }
            Err((StatusCode::NOT_FOUND, "Poster image not found".to_string()))
        }
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve poster image: {error}"),
        )),
    }
}

/// Serves cached backdrop images from local disk, or redirects to remote TMDB if not yet cached.
pub async fn get_backdrop_handler(
    State(state): State<ImageState>,
    Path(filename): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    match state.image_store.get_backdrop_bytes(&filename).await {
        Ok(Some(bytes)) => Ok(serve_image_bytes(&filename, bytes)),
        Ok(None) => {
            let id = filename
                .trim_end_matches(".jpg")
                .trim_end_matches(".jpeg")
                .trim_end_matches(".png")
                .trim_end_matches(".webp");

            let mut maybe_url = None;
            if let Some(ref catalog_store) = state.catalog_store {
                maybe_url = catalog_store.get_raw_backdrop_url(id).await.unwrap_or(None);
            }
            if maybe_url.is_none() {
                if let Some(ref detail_store) = state.detail_store {
                    maybe_url = detail_store
                        .get_show_detail(id)
                        .await
                        .ok()
                        .flatten()
                        .and_then(|d| d.backdrop_url);
                }
            }

            if let Some(remote_url) = maybe_url {
                if remote_url.starts_with("http://") || remote_url.starts_with("https://") {
                    return Ok(image_redirect_response(&remote_url));
                }
            }
            Err((
                StatusCode::NOT_FOUND,
                "Backdrop image not found".to_string(),
            ))
        }
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve backdrop image: {error}"),
        )),
    }
}

/// Serves cached episode still images from local disk, or redirects to remote TMDB if not yet cached.
pub async fn get_still_handler(
    State(state): State<ImageState>,
    Path(filename): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    match state.image_store.get_still_bytes(&filename).await {
        Ok(Some(bytes)) => Ok(serve_image_bytes(&filename, bytes)),
        Ok(None) => {
            let clean = filename.trim_start_matches('/');
            let remote_url = if clean.starts_with("http://") || clean.starts_with("https://") {
                clean.to_string()
            } else {
                format!("https://image.tmdb.org/t/p/w300/{clean}")
            };

            Ok(image_redirect_response(&remote_url))
        }
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve still image: {error}"),
        )),
    }
}

fn image_redirect_response(remote_url: &str) -> Response {
    let mut response = Redirect::temporary(remote_url).into_response();
    response.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600, stale-while-revalidate=86400"),
    );
    response
}

fn serve_image_bytes(filename: &str, bytes: Vec<u8>) -> Response {
    let mime = mime_guess::from_path(filename)
        .first_raw()
        .unwrap_or("image/jpeg");

    let mut headers = HeaderMap::new();
    if let Ok(content_type) = HeaderValue::from_str(mime) {
        headers.insert(CONTENT_TYPE, content_type);
    }
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );

    (StatusCode::OK, headers, bytes).into_response()
}
