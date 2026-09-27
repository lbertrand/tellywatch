use axum::http::{StatusCode, Uri};
use axum::response::IntoResponse;
use backend::{static_asset_handler, EmbeddedAssets};
use std::path::{Path, PathBuf};

#[test]
fn frontend_index_and_trunk_toml_reside_strictly_within_crates_frontend() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_dir = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("Failed to locate workspace root");

    // Must NOT exist at repository root
    assert!(
        !workspace_dir.join("index.html").exists(),
        "index.html must not reside at repository root"
    );
    assert!(
        !workspace_dir.join("Trunk.toml").exists(),
        "Trunk.toml must not reside at repository root"
    );

    // MUST exist strictly within crates/frontend
    let frontend_dir = workspace_dir.join("crates").join("frontend");
    assert!(
        frontend_dir.join("index.html").exists(),
        "index.html must reside in crates/frontend/"
    );
    assert!(
        frontend_dir.join("Trunk.toml").exists(),
        "Trunk.toml must reside in crates/frontend/"
    );
}

#[test]
fn tellywatch_dist_dir_points_to_frontend_dist() {
    let dist_dir_str = env!("TELLYWATCH_DIST_DIR");
    let dist_dir = Path::new(dist_dir_str);

    assert!(
        dist_dir.is_dir(),
        "TELLYWATCH_DIST_DIR ({dist_dir_str}) must be an existing directory"
    );
    assert!(
        dist_dir.ends_with("crates/frontend/dist")
            || dist_dir.to_str().unwrap().contains("crates/frontend/dist"),
        "TELLYWATCH_DIST_DIR ({dist_dir_str}) must point inside crates/frontend/dist"
    );
}

#[tokio::test]
async fn backend_server_serves_embedded_assets_from_frontend_dist() {
    // Check that index.html exists in EmbeddedAssets
    let index_file = EmbeddedAssets::get("index.html");
    assert!(
        index_file.is_some(),
        "EmbeddedAssets must contain index.html embedded from TELLYWATCH_DIST_DIR"
    );

    // Check that static asset handler serves index.html at root
    let response = static_asset_handler(Uri::from_static("/"))
        .await
        .into_response();
    assert_eq!(response.status(), StatusCode::OK);

    // Check that static asset handler serves brand logo and icon
    let response_logo = static_asset_handler(Uri::from_static("/tellywatch-logo.png"))
        .await
        .into_response();
    assert_eq!(response_logo.status(), StatusCode::OK);

    let response_icon = static_asset_handler(Uri::from_static("/tellywatch-icon.svg"))
        .await
        .into_response();
    assert_eq!(response_icon.status(), StatusCode::OK);

    // Check that at least one wasm file was produced and embedded
    let wasm_files: Vec<_> = EmbeddedAssets::iter()
        .filter(|name| name.ends_with(".wasm"))
        .collect();
    assert!(
        !wasm_files.is_empty(),
        "EmbeddedAssets must contain at least one .wasm artifact compiled by trunk"
    );
}
