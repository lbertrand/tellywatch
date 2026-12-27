use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// Resolves the workspace root from the backend crate's manifest directory.
///
/// The backend crate lives at `<workspace_root>/crates/backend`, so the workspace
/// root is two parent directories up.
fn workspace_root(manifest_dir: &Path) -> PathBuf {
    manifest_dir
        .parent()
        .expect("crates/backend must have a parent (crates/)")
        .parent()
        .expect("crates/ must have a parent (workspace root)")
        .to_path_buf()
}

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let workspace = workspace_root(&manifest_dir);
    let frontend_dir = workspace.join("crates/frontend");

    // Instruct Cargo to re-run this build script when frontend sources change.
    println!(
        "cargo:rerun-if-changed={}",
        frontend_dir.join("src").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        frontend_dir.join("Cargo.toml").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        frontend_dir.join("style").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        frontend_dir.join("index.html").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        frontend_dir.join("Trunk.toml").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        workspace.join("docs/assets").display()
    );
    println!("cargo:rerun-if-env-changed=TELLYWATCH_PREBUILT_DIST_DIR");

    if let Ok(prebuilt) = std::env::var("TELLYWATCH_PREBUILT_DIST_DIR") {
        let trimmed = prebuilt.trim();
        if !trimmed.is_empty() {
            let prebuilt_path = PathBuf::from(trimmed);
            if !prebuilt_path.is_dir() {
                panic!(
                    "TELLYWATCH_PREBUILT_DIST_DIR is set to `{}`, which is not a directory",
                    prebuilt_path.display()
                );
            }
            println!(
                "cargo:rustc-env=TELLYWATCH_DIST_DIR={}",
                prebuilt_path.display()
            );
            return;
        }
    }

    // Locate the `trunk` binary. Override via TRUNK env variable (useful in CI).
    let trunk = std::env::var("TRUNK").unwrap_or_else(|_| "trunk".to_string());

    // Invoke `trunk build` from within `crates/frontend` so that Trunk.toml
    // is discovered and `dist/` is written to `crates/frontend/dist/`.
    //
    // In dev profile (`cargo build` / `cargo test`), Trunk skips `wasm-opt`.
    // In release profile (`cargo build --release`), `--release` is forwarded to Trunk.
    let mut cmd = Command::new(&trunk);
    cmd.arg("build")
        .current_dir(&frontend_dir)
        .env("CARGO_TARGET_DIR", workspace.join("target/wasm"))
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_WRAPPER");

    if std::env::var("PROFILE").as_deref() == Ok("release") {
        cmd.arg("--release");
    }

    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("Failed to spawn `trunk build`: {e}"));

    if !status.success() {
        panic!("`trunk build` failed with exit code {:?}", status.code());
    }

    // Verify the dist directory was produced.
    let dist = frontend_dir.join("dist");
    if !dist.is_dir() {
        panic!(
            "`trunk build` succeeded but `{}` is not a directory",
            dist.display()
        );
    }

    // Expose the absolute dist path via a compile-time env var so that
    // EmbeddedAssets can reference it with `#[folder = env!(...)]`.
    println!("cargo:rustc-env=TELLYWATCH_DIST_DIR={}", dist.display());
}
