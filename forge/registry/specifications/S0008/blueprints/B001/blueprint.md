# B001: Project Rebrand to TellyWatch & Visual Asset Integration

## 1. OBJECTIVE
- INTENT: Rename the project from WarpStream to TellyWatch, move frontend assets to crates/frontend, and update visual branding.
- GOAL: The compiled binary is `tellywatch`, state is stored in `~/.tellywatch/`, and all UI and docs reflect the TellyWatch brand.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The rebrand touches the cargo workspace setup, build orchestration in `crates/backend/build.rs`, environment variable configuration for state paths, frontend application routing for static assets, and the UI header component. No new architectural layers are added.

### 2.2 Interface Contracts (RE-29)
- Application Config Resolution: `crates/engine/src/config.rs` (or equivalent) resolves the home directory and appends `.tellywatch`.
- Frontend Build Env: `TELLYWATCH_DIST_DIR` is exported by `crates/backend/build.rs` and used by `rust-embed`.

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- File System Boundary: Path resolution uses `dirs::home_dir()` and defaults to `.tellywatch`.

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Static Assets:
  - Parent Mount File: `crates/backend/src/server.rs` (or `router.rs`)
  - Mount Point / Shell: Axum Router
  - Route / Command: `/tellywatch-logo.png`, `/tellywatch-icon.svg`
  - Call-Chain Trace: `Axum Router -> Asset Handler -> Embedded Asset Content`
  - Event / Trigger: HTTP GET request for the asset path.
- Application Shell Branding:
  - Parent Mount File: `crates/frontend/src/app.rs` or `index.html`
  - Mount Point / Shell: Leptos Root App and HTML Document
  - Call-Chain Trace: `Browser Load -> index.html -> Leptos Mount -> App/Header Rendering`
  - Event / Trigger: Page Load.

### 2.5 Hyrum's Law Awareness
- Tools relying on `~/.warpstream` or `warpstream` in `ps -ef` will fail. Users will need to manually migrate existing databases to `.tellywatch`.

### 2.6 External Dependencies (RE-35)
- None.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- backend_binary_target_name: GIVEN the workspace configuration WHEN building the default package THEN the resulting executable binary SHALL be named `tellywatch`.
- default_data_directory_resolution: GIVEN no explicit database environment variables WHEN the application initializes configuration THEN the storage path SHALL resolve under `~/.tellywatch/`.
- static_asset_brand_endpoints: GIVEN the running backend HTTP server WHEN requesting GET `/tellywatch-logo.png` and GET `/tellywatch-icon.svg` THEN the server SHALL respond with HTTP 200 and valid image content types.
- header_brand_dom_text: GIVEN the mounted Leptos frontend shell WHEN inspecting the brand DOM elements THEN the container SHALL contain text "TELLY", "WATCH", and "Local-First TV Series Tracker".
- html_document_title_and_favicon: GIVEN the root HTML document WHEN parsed by the browser THEN the title tag SHALL be "TellyWatch - Local-First TV Series Tracker" and the favicon link SHALL target the TellyWatch icon.
- frontend_asset_colocation: GIVEN the repository root WHEN inspecting file topology THEN index.html and Trunk.toml SHALL reside strictly within crates/frontend.
- project_documentation_consistency: GIVEN project documentation files WHEN evaluated for brand identity THEN README.md, docs/prd.md, docs/ard.md, and vision.md SHALL reference TellyWatch, `tellywatch` commands, and the updated asset paths.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Legacy String Leakage): No user-facing text, binary targets, default paths, active route URLs, or primary documentation files SHALL contain the substring "warpstream" (case-insensitive) except in archival historical changelogs.
- P-2 (Local Path Containment): All persistent files created by default application execution SHALL reside strictly within the user's `~/.tellywatch/` home directory.
- P-3 (Frontend Encapsulation): No frontend build manifests (index.html, Trunk.toml) SHALL reside at the Cargo workspace root.

## 4. SUCCESS CRITERIA
- `cargo build --bin tellywatch` compiles successfully.
- `cargo test --all` passes.
- All documentation files updated to TellyWatch.
