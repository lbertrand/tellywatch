# S0008: Project Rebrand to TellyWatch & Visual Asset Integration

## 1. STATEMENT OF INTENT
- INTENT: Rename the project, binary executable, configuration storage path, documentation, and UI branding from WarpStream to TellyWatch, eliminating naming collisions with external infrastructure projects, integrating a unified vector visual identity, and colocating frontend build assets within crates/frontend.
- SCOPE: Cargo workspace binary target configuration, local filesystem database and cache path resolution, frontend navigation header brand components and HTML title/favicon metadata, colocation of index.html and Trunk.toml inside crates/frontend, static asset distribution endpoints, README.md, architectural and product requirements documentation (docs/prd.md, docs/ard.md), and project vision (vision.md).
- GOAL: The compiled binary executes under the name `tellywatch`, manages state strictly in `~/.tellywatch/`, all documentation files reference TellyWatch, index.html and Trunk.toml are cleanly encapsulated in crates/frontend, and the system renders the TellyWatch brand identity across all user-facing interfaces with zero regressions across existing quality gates.
- CLOSED LOOP (RE-79): CLI/Browser Launch (`tellywatch`) -> State Resolution (`~/.tellywatch/tellywatch.db`) -> Static Asset Hydration (`/tellywatch-logo.png`, `/tellywatch-icon.svg`) -> Observable Presentation (Browser title "TellyWatch", header brand badge "TELLYWATCH", tagline "Local-First TV Series Tracker", and crisp vector favicon in browser tab).

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The system SHALL build and package the primary backend binary under the executable name `tellywatch`.
- Ubiquitous: The system SHALL resolve its default configuration, SQLite database, and image cache directory to `~/.tellywatch/`.
- Ubiquitous: The system SHALL serve the new visual assets via HTTP endpoints at `/tellywatch-logo.png` and `/tellywatch-icon.svg`.
- Ubiquitous: The system SHALL colocate index.html and Trunk.toml inside crates/frontend and update backend build orchestration to execute trunk build within crates/frontend.
- Ubiquitous: The system SHALL update README.md, docs/prd.md, docs/ard.md, and forge/registry/vision.md to consistently reference the TellyWatch name, `tellywatch` CLI commands, and new brand assets.
- Event-driven: WHEN the frontend mounts in a browser, the system SHALL set the document title to "TellyWatch - Local-First TV Series Tracker".
- Event-driven: WHEN rendering the navigation header, the system SHALL render the brand section with the two-tone typography "TELLYWATCH" and tagline "Local-First TV Series Tracker".
- State-driven: WHILE the browser tab is displayed, the system SHALL display the faithful bold vector TV and antenna icon as the browser favicon.
- Unwanted: IF an existing database file is not found at `~/.tellywatch/tellywatch.db` upon initial execution, the system SHALL provision a fresh SQLite database and schema migrations at `~/.tellywatch/tellywatch.db`.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the `tellywatch` binary launches on a machine without prior installation, the system SHALL create the `~/.tellywatch/` directory tree and initialize persistent storage.
- Ubiquitous: The system SHALL provide persistent access via the settings modal gear icon (⚙️) to inspect storage status showing `~/.tellywatch/tellywatch.db`.
- State-driven: WHILE the backend server is operational, the system SHALL log startup and listening status referencing the `tellywatch` service name and `~/.tellywatch/` path.
- Unwanted: IF the user specifies an explicit custom database URL or path, the system SHALL override the default `~/.tellywatch/tellywatch.db` location without crashing.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present the TellyWatch brand identity across the global application shell navigation header and the root HTML page.
- State-driven: WHILE no shows are tracked on cold launch, the system SHALL display the empty state hero with the TellyWatch brand logo and welcome message.
- State-driven: WHILE assets or data are loading, the system SHALL maintain the persistent TellyWatch brand header without layout shift.
- Event-driven: WHEN navigating between application views, the system SHALL retain the static TellyWatch brand header and favicon.
- Unwanted: IF static asset loading for the logo fails, the system SHALL fall back to inline SVG brandmark rendering and textual "TELLYWATCH" presentation.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User executes `cargo run --bin tellywatch` from the workspace terminal.
2. Step 2 (Navigation): User observes the terminal startup banner confirming `tellywatch` initialized storage at `~/.tellywatch/tellywatch.db` and is listening on `127.0.0.1:9090`.
3. Step 3 (Initial Observation): User opens `http://127.0.0.1:9090` in a browser and observes the browser tab title "TellyWatch - Local-First TV Series Tracker" and the glowing cyan/indigo TV vector favicon.
4. Step 4 (Execution): User inspects the top navigation bar and verifies the brand section displays the inline vector `IconMark`, the two-tone typography "TELLYWATCH", and the tagline "Local-First TV Series Tracker".
5. Step 5 (Final Observation): User opens README.md, docs/prd.md, and docs/ard.md and verifies all titles, examples, run instructions, and asset links reference TellyWatch and `tellywatch`.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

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

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Renaming internal Rust crate directories (`crates/backend`, `crates/engine`, `crates/frontend`, `crates/shared`), which remain clean and generic.
- Non-Goal: Automated data migration scripts copying historical databases from `~/.warpstream/` to `~/.tellywatch/` (manual directory move is sufficient).
- Non-Goal: Retaining obsolete raster PNG icon copies when the official brand standard is the vector SVG.

### 4.2 Technical Constraints (RE-35)
- Standard Tooling: Uses existing Cargo workspace configuration, Leptos WASM components, and Axum static embedding without introducing new external dependencies.

### 4.3 Architectural Rationale
- Selected Approach: Comprehensive atomic rebrand across binary name, paths, UI assets, documentation, and metadata to eliminate third-party naming collision with the WarpStream Kafka platform while establishing a strong British television identity and clean crate encapsulation.
- Alternatives Considered: Retaining the binary name `warpstream` while only changing UI text (discarded: causes developer and user confusion); adopting "NextWatch" (discarded: active trademark and product collisions in TV tracking); keeping index.html at workspace root (discarded: pollutes root and leaks frontend bundler details).
- Expected Consequences: Existing local databases at `~/.warpstream/` will not be read automatically; fresh installations will begin with a clean database at `~/.tellywatch/`.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- `cargo build --bin tellywatch` compiles cleanly with zero warnings or errors.
- `cargo test --all` passes 100% of unit and integration tests across the workspace.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass with zero violations.
- Document title, favicon, header brandmark, and settings path reflect TellyWatch.
- README.md, docs/prd.md, docs/ard.md, and vision.md completely reflect TellyWatch branding, commands, and visual assets.
- `index.html` and `Trunk.toml` are encapsulated inside `crates/frontend/` and removed from workspace root.
