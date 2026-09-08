# PRODUCT VISION

## 1. STATEMENT OF INTENT
### 1.1 The Problem
Media enthusiasts in the United Kingdom face fragmented, high-latency, and privacy-invasive tracking across multiple TV streaming and broadcast services. Existing cloud trackers store user viewing habits on remote servers, rely on active network connections causing loading spinners, and default to US release schedules—leaving UK viewers unsure when shows drop on UK platforms (Sky TV, BBC iPlayer, ITVX, Channel 4, Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, and NOW).

### 1.2 The Solution
WarpStream is a local-first, privacy-focused personal TV series tracker and discovery engine engineered as a 100% Rust single-binary application. Simple execution of `warpstream` launches a lightweight Axum HTTP backend server, embeds a SQLite + FTS5 database engine at `~/.warpstream/warpstream.db`, and automatically opens a cinematic, responsive Leptos WebAssembly (WASM) Web UI in the browser. It delivers sub-10ms offline title search, custom UK provider subscription filtering, and automated UK episode drop notifications.

## 2. TARGET AUDIENCE
* UK Media Enthusiasts: Viewers located in the United Kingdom looking for accurate UK broadcast drops and streaming availability across their active subscriptions without cloud tracking or user profiling.
* Power Users & Privacy Advocates: Users who insist on 100% local data ownership, sub-millisecond local search performance, and complete offline usability.

## 3. CORE VALUES & FEATURES

### 3.1 Local-First Architecture & Privacy Ownership (Provable Properties Catalog)
* Ubiquitous: The system SHALL store all user tracking state, viewing history, watchlist items, and subscription preferences strictly in a local SQLite database (`~/.warpstream/warpstream.db`) without remote telemetry, background tracking, or user profiling.
* P-1 (Data Sovereignty): All user data and watchlist state MUST remain on the local filesystem and never be transmitted to external servers.
* P-2 (Local Performance Bounds): All catalog searches and viewing progress calculations MUST complete in < 10ms.

### 3.2 Single Binary Portability & Embedded WASM
* Ubiquitous: The system SHALL compile Axum REST server handlers, SQLite database migrations, compiled Leptos WebAssembly UI binaries, and CSS assets into a single standalone executable file (`warpstream`).

### 3.3 Full Operational Lifecycle & Closed Loops
* Ubiquitous: The system SHALL define complete closed user loops (RE-79) for all data flows, ensuring no orphan data sources or unmounted components (RE-82). Every feature from onboarding to watchlist progress MUST deliver its full lifecycle (RE-80).

### 3.4 Offline Usability & Interactive Discovery
* State-driven: WHILE network connectivity is unavailable, the system SHALL execute catalog searches, watchlist interactions, and viewing progress calculations locally via SQLite FTS5 in under 10 milliseconds.
* Ubiquitous: The system SHALL present an interactive Show Detail Page with Expanded Bobble Hover Cards, Playable Trailer Modals, and Categorized Discovery Feeds for an immersive cinematic experience.

### 3.5 Multi-Provider UK Schedule Discovery & Verification
* Event-driven: WHEN the periodic background sync worker executes, the system SHALL query TVMaze GB broadcast schedules (`country=GB`) and TMDB/JustWatch UK streaming availability feeds to index normalized release events into the local database.
* Event-driven: WHEN fetching incremental updates, the system SHALL execute Delta Synchronization via the TVMaze Updates API to minimize network payload.

### 3.6 Custom Subscription Filtering & Alerts
* State-driven: WHILE filtering upcoming drops and release alerts, the system SHALL evaluate show availability strictly against the user's active UK subscriptions to eliminate notification fatigue.
* Event-driven: WHEN a tracked series drops a new episode in the UK matching an active subscription, the system SHALL trigger an in-app header notification and native OS desktop alerts.
* Event-driven: WHEN evaluating recommendations, the system SHALL apply a "Because You Watched" personal recommendation engine, filtered by UK Content Ratings and Maturity Guidance controls.

## 4. ALTERNATIVE EXPLORATION
* Cloud-Hosted TV Tracker APIs (e.g., Trakt.tv, TV Time): Discarded because third-party cloud APIs introduce tracking telemetry, mandatory user authentication, network downtime risk, and default to US release schedules rather than verified UK broadcast drops.

## 5. GLOBAL TECHNICAL ENVIRONMENT
* Primary Language: Rust 2024 Edition (`unsafe_code = "forbid"`)
* Architecture: Cargo Workspace layout structured as atomic vertical slices (RE-30) delivering closed user loops (RE-79), ensuring interactive wiring (RE-81), orphan detection (RE-82), parent blast radius definition (RE-83), and full call-chain traces (RE-84). Comprising:
  * `engine`: Core DB models, SQLite migrations, FTS5 queries, and TMDB/TVMaze API provider adapters (`trait MetadataProvider`).
  * `backend`: Axum HTTP REST server (`127.0.0.1:9090`), background sync tasks, and static asset embedding (`rust-embed`).
  * `frontend`: Leptos WebAssembly (WASM) Single Page Application Web UI.
  * `shared`: Shared domain models, DTOs, and serialization types.
* State Management: Local SQLite (`~/.warpstream/warpstream.db`) with WAL mode and Tier 1 FTS5 full-text search index.
* Code Style: Idiomatic Rust enforced via `cargo fmt --check` and strict Clippy lints (`cargo clippy --all-targets -- -D warnings`).
* Testing Strategy: `cargo test` unit and integration tests using `tempfile` isolated databases and `wiremock` external API stubs, verifying operational and interactive wiring (RE-81) and targeting 90% pure domain coverage. Personas (Inspector, Auditor, Chief) strictly enforce testing of observable UI state outcomes.
* UI/UX & Design System Principles:
  * Theme & Palette: "Cinematic Midnight" dark theme with surface backgrounds (`#0B0F19`, `#111827`), high-contrast text (`#F9FAFB`), muted metadata (`#9CA3AF`), and indigo/cyan accent highlights (`#6366F1` / `#38BDF8`).
  * Geometry & Aspect Ratios: Show poster cards SHALL strictly enforce 2:3 aspect ratio (`aspect-[2/3]`); backdrops, stills, and trailer modals SHALL enforce 16:9 aspect ratio (`aspect-video`).
  * Micro-Interactions & Latency: Optimistic UI mutations (<16ms) with automatic rollback on error, 300ms search input debounce, 250ms hover zoom expansion delay, and screen boundary collision containment for expanded cards.
  * Layout Stability: Shimmering skeleton loaders for all asynchronous data queries to ensure zero layout shift (CLS = 0); auto-dismissing toast notifications (4 seconds).
  * Accessibility & Modal Isolation: Active modals SHALL trap keyboard focus, lock document body background scrolling, and close cleanly on `Escape` key or backdrop click.
  * UK Localization Visuals: Official BBFC certification badges (U, PG, 12, 15, 18) and prominent UK provider badges distinguishing Free-to-Air vs Subscription services.
* Quality Gates: Mandated `test`, `static_analysis`, `style`, and `coverage` quality gates in `forge/registry/manifest.json`.

## 6. SUCCESS CRITERIA
* Sub-10ms query and search response time via local SQLite FTS5 index.
* Application launch and local HTTP server start time under 500 milliseconds.
* Zero false-positive drop alerts for streaming providers outside the user's active UK subscription profile.
* 100% test pass rate across `cargo test` and zero warnings in `cargo clippy --all-targets -- -D warnings`.

## 7. CONSTRAINTS & BOUNDARIES
### 7.1 Constraints
- Target platform: Standalone macOS, Linux, and Windows desktop binary.
- Requires valid TMDB API key for initial metadata hydration.
- Schedule verification requires TVMaze `country=GB` confirmation.

### 7.2 Non-Goals (The Forbidden Zone)
- Cloud user account creation, remote user authentication, or cross-device telemetry.
- Direct torrenting, pirate link aggregation, or unauthorized video streaming hosting.
