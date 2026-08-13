use axum::{
    body::Body,
    http::{header, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "static/"]
pub struct EmbeddedAssets;

/// Axum handler for serving embedded static assets with SPA fallback to `index.html`.
pub async fn static_asset_handler(uri: Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches('/');

    let target_path = if path.is_empty() { "index.html" } else { path };

    match EmbeddedAssets::get(target_path) {
        Some(content) => {
            let mime = mime_guess::from_path(target_path).first_or_octet_stream();
            Response::builder()
                .status(StatusCode::OK)
                .header(
                    header::CONTENT_TYPE,
                    HeaderValue::from_str(mime.as_ref())
                        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
                )
                .body(Body::from(content.data))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        None => {
            // SPA fallback to index.html if specific file not found
            if let Some(index) = EmbeddedAssets::get("index.html") {
                Response::builder()
                    .status(StatusCode::OK)
                    .header(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("text/html; charset=utf-8"),
                    )
                    .body(Body::from(index.data))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
            } else {
                StatusCode::NOT_FOUND.into_response()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod when_handling_static_assets {
        use super::*;

        #[tokio::test]
        async fn serves_embedded_index_html_at_root() {
            let response = static_asset_handler(Uri::from_static("/"))
                .await
                .into_response();
            assert_eq!(response.status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn serves_existing_static_css_asset() {
            let response = static_asset_handler(Uri::from_static("/style/main.css"))
                .await
                .into_response();
            assert_eq!(response.status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn serves_embedded_index_html_at_explicit_path() {
            let response = static_asset_handler(Uri::from_static("/index.html"))
                .await
                .into_response();
            assert_eq!(response.status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn falls_back_to_index_html_for_unknown_paths() {
            let response = static_asset_handler(Uri::from_static("/nonexistent/page"))
                .await
                .into_response();
            assert_eq!(response.status(), StatusCode::OK);
        }
    }
}
