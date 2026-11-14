use axum::{
    body::Body,
    http::{header, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

/// Embeds the compiled Trunk WASM frontend distribution directory.
///
/// The `dist/` directory is produced by `trunk build` during the backend's
/// Cargo build script (`build.rs`). The `TELLYWATCH_DIST_DIR` environment
/// variable is set by the build script to the absolute path of that directory,
/// ensuring rust-embed picks up the real Trunk output rather than any
/// placeholder.
#[derive(RustEmbed)]
#[folder = "$TELLYWATCH_DIST_DIR"]
pub struct EmbeddedAssets;

/// Axum handler for serving embedded static assets with SPA fallback to `index.html`.
pub async fn static_asset_handler(uri: Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches('/');

    let target_path = if path.is_empty() { "index.html" } else { path };

    match EmbeddedAssets::get(target_path) {
        Some(content) => {
            let mime = mime_guess::from_path(target_path).first_or_octet_stream();
            let cache_control = if target_path == "index.html" {
                HeaderValue::from_static("no-cache")
            } else {
                HeaderValue::from_static("public, max-age=31536000, immutable")
            };

            Response::builder()
                .status(StatusCode::OK)
                .header(
                    header::CONTENT_TYPE,
                    HeaderValue::from_str(mime.as_ref())
                        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
                )
                .header(header::CACHE_CONTROL, cache_control)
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
                    .header(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"))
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

        /// Verifies that trunk build produced and embedded a WASM binary artifact.
        ///
        /// GIVEN the backend binary is compiled via `cargo build`,
        /// WHEN the build script executes `trunk build`,
        /// THEN at least one `.wasm` file SHALL be discoverable in EmbeddedAssets,
        /// proving the Trunk WASM frontend was compiled and embedded (RE-77).
        #[test]
        fn embedded_assets_contain_trunk_generated_wasm_binary() {
            let wasm_files: Vec<_> = EmbeddedAssets::iter()
                .filter(|name| name.ends_with(".wasm"))
                .collect();
            assert!(
                !wasm_files.is_empty(),
                "EmbeddedAssets must contain at least one .wasm file from trunk build; \
                 found none. Trunk may not have run or dist/ may not have been embedded. \
                 Files found: {:?}",
                EmbeddedAssets::iter().collect::<Vec<_>>()
            );
        }

        /// Verifies that trunk build produced and embedded the JS bindgen glue artifact.
        ///
        /// GIVEN the backend binary is compiled via `cargo build`,
        /// WHEN the build script executes `trunk build`,
        /// THEN at least one `.js` file SHALL be discoverable in EmbeddedAssets,
        /// proving the wasm-bindgen JS glue was produced and embedded (RE-77).
        #[test]
        fn embedded_assets_contain_trunk_generated_js_glue() {
            let js_files: Vec<_> = EmbeddedAssets::iter()
                .filter(|name| name.ends_with(".js"))
                .collect();
            assert!(
                !js_files.is_empty(),
                "EmbeddedAssets must contain at least one .js file from trunk build; \
                 found none. Files found: {:?}",
                EmbeddedAssets::iter().collect::<Vec<_>>()
            );
        }

        /// Verifies that trunk build produced and embedded the hashed CSS asset.
        ///
        /// GIVEN the backend binary is compiled via `cargo build`,
        /// WHEN the build script executes `trunk build`,
        /// THEN at least one `.css` file SHALL be discoverable in EmbeddedAssets,
        /// proving the Midnight theme stylesheet was bundled by trunk (RE-77).
        #[test]
        fn embedded_assets_contain_trunk_generated_css_stylesheet() {
            let css_files: Vec<_> = EmbeddedAssets::iter()
                .filter(|name| name.ends_with(".css"))
                .collect();
            assert!(
                !css_files.is_empty(),
                "EmbeddedAssets must contain at least one .css file from trunk build; \
                 found none. Files found: {:?}",
                EmbeddedAssets::iter().collect::<Vec<_>>()
            );
        }

        /// Verifies that trunk build produced and embedded the brand logo and icon.
        #[test]
        fn embedded_assets_contain_brand_logo_and_icon() {
            let logo = EmbeddedAssets::get("tellywatch-logo.png");
            assert!(
                logo.is_some(),
                "EmbeddedAssets must contain tellywatch-logo.png. Files found: {:?}",
                EmbeddedAssets::iter().collect::<Vec<_>>()
            );

            let icon = EmbeddedAssets::get("tellywatch-icon.svg");
            assert!(
                icon.is_some(),
                "EmbeddedAssets must contain tellywatch-icon.svg. Files found: {:?}",
                EmbeddedAssets::iter().collect::<Vec<_>>()
            );

            let logo_svg = EmbeddedAssets::get("tellywatch-logo.svg");
            assert!(
                logo_svg.is_some(),
                "EmbeddedAssets must contain tellywatch-logo.svg. Files found: {:?}",
                EmbeddedAssets::iter().collect::<Vec<_>>()
            );
        }

        /// Verifies that the brand logo can be served with image/png MIME type.
        #[tokio::test]
        async fn serves_brand_logo_with_image_png_content_type() {
            let response = static_asset_handler(Uri::from_static("/tellywatch-logo.png"))
                .await
                .into_response();

            assert_eq!(response.status(), StatusCode::OK);
            let content_type = response
                .headers()
                .get("content-type")
                .expect("content-type header must be present");
            assert!(
                content_type.to_str().unwrap().contains("image/png"),
                "Brand logo must be served with image/png content-type, got: {:?}",
                content_type
            );
        }

        /// Verifies that the brand icon / favicon can be served with image/svg+xml MIME type.
        #[tokio::test]
        async fn serves_brand_icon_with_image_svg_content_type() {
            let response = static_asset_handler(Uri::from_static("/tellywatch-icon.svg"))
                .await
                .into_response();

            assert_eq!(response.status(), StatusCode::OK);
            let content_type = response
                .headers()
                .get("content-type")
                .expect("content-type header must be present");
            assert!(
                content_type.to_str().unwrap().contains("image/svg+xml"),
                "Brand icon must be served with image/svg+xml content-type, got: {:?}",
                content_type
            );
        }

        /// Verifies that the WASM binary can be served with the correct MIME type.
        #[tokio::test]
        async fn serves_wasm_binary_with_application_wasm_content_type() {
            let wasm_name = EmbeddedAssets::iter()
                .find(|name| name.ends_with(".wasm"))
                .expect("At least one .wasm file must be embedded");

            let uri_str = format!("/{wasm_name}");
            let uri: Uri = uri_str.parse().expect("Valid URI from wasm filename");

            let response = static_asset_handler(uri).await.into_response();

            assert_eq!(response.status(), StatusCode::OK);
            let content_type = response
                .headers()
                .get("content-type")
                .expect("content-type header must be present");
            assert!(
                content_type.to_str().unwrap().contains("application/wasm"),
                "WASM asset must be served with application/wasm content-type, got: {:?}",
                content_type
            );
        }

        /// Verifies that the CSS stylesheet can be served with text/css MIME type.
        #[tokio::test]
        async fn serves_css_stylesheet_with_text_css_content_type() {
            let css_name = EmbeddedAssets::iter()
                .find(|name| name.ends_with(".css"))
                .expect("At least one .css file must be embedded");

            let uri: Uri = format!("/{css_name}").parse().unwrap();
            let response = static_asset_handler(uri).await.into_response();

            assert_eq!(response.status(), StatusCode::OK);
            let content_type = response
                .headers()
                .get("content-type")
                .expect("content-type header must be present");
            assert!(
                content_type.to_str().unwrap().contains("text/css"),
                "CSS asset must be served with text/css content-type, got: {:?}",
                content_type
            );
        }

        /// Verifies that the JS glue script can be served with application/javascript or text/javascript MIME type.
        #[tokio::test]
        async fn serves_js_glue_with_javascript_content_type() {
            let js_name = EmbeddedAssets::iter()
                .find(|name| name.ends_with(".js"))
                .expect("At least one .js file must be embedded");

            let uri: Uri = format!("/{js_name}").parse().unwrap();
            let response = static_asset_handler(uri).await.into_response();

            assert_eq!(response.status(), StatusCode::OK);
            let content_type = response
                .headers()
                .get("content-type")
                .expect("content-type header must be present");
            assert!(
                content_type.to_str().unwrap().contains("javascript"),
                "JS asset must be served with javascript content-type, got: {:?}",
                content_type
            );
        }

        #[tokio::test]
        async fn static_asset_handler_handles_nested_paths() {
            let response = static_asset_handler(Uri::from_static("/nested/deep/path/resource"))
                .await
                .into_response();
            assert_eq!(response.status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn static_asset_handler_handles_empty_and_root_variations() {
            let response_root = static_asset_handler(Uri::from_static("/"))
                .await
                .into_response();
            assert_eq!(response_root.status(), StatusCode::OK);

            let response_index = static_asset_handler(Uri::from_static("/index.html"))
                .await
                .into_response();
            assert_eq!(response_index.status(), StatusCode::OK);

            let response_query = static_asset_handler(Uri::from_static("/?v=123"))
                .await
                .into_response();
            assert_eq!(response_query.status(), StatusCode::OK);

            let response_index_query = static_asset_handler(Uri::from_static("/index.html?v=123"))
                .await
                .into_response();
            assert_eq!(response_index_query.status(), StatusCode::OK);
        }

        #[test]
        fn embedded_assets_iteration_and_discovery() {
            let filenames: Vec<_> = EmbeddedAssets::iter().collect();
            assert!(!filenames.is_empty());
            assert!(filenames.iter().any(|f| f.contains("index.html")));
        }
    }
}
