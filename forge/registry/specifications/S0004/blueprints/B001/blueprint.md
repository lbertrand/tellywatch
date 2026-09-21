# B001: Local-First Catalog, Sub-10ms FTS5 Search & Navigation Overhaul

## 1. OBJECTIVE
- INTENT: Implement sub-10ms offline title search via SQLite FTS5, cache TMDB show metadata locally into SQLite with local-first offline resilience (zero-crash boot, 24h freshness throttle, and smart cumulative snapshot resolution), streamline top navigation to a lean 2-tab + search bar + settings gear layout, and upgrade first-run onboarding into a friendly 2-step setup with an optional TMDB key. Include a responsive, multi-column wide modal for settings to prevent vertical overflow.
- GOAL: Deliver instant local catalog search while caching TMDB metadata into the local database, operating resiliently offline, removing header clutter, and simplifying settings access, fulfilling Specification S0004.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0004 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core: `crates/engine/src/pure/fts_query.rs` sanitizes search queries to escape special characters and format token prefix searches.
- SQLite Store: `crates/engine/src/sqlite/catalog.rs` encapsulates `CatalogStore` implementation, FTS5 table interactions, and `catalog_sync_metadata` table management without inflating `sqlite.rs`.
- Ingestion Worker: `crates/engine/src/tmdb/seeder.rs` implements local-first sync with 24h cooldown check, cumulative date resolution (today -> yesterday fallback), non-fatal offline error handling, and pure Rust `flate2` streaming decompression for `.json.gz` dumps, mounted during server boot in `crates/backend/src/main.rs`.
- REST Routing: `crates/backend/src/routes/catalog.rs` provides `GET /api/v1/shows/search`, `GET /api/v1/catalog/status`, and `POST /api/v1/catalog/sync`, registered in `crates/backend/src/lib.rs` and `state.rs`.
- Streamlined Header: `crates/frontend/src/components/header.rs` renders `[Home] [Watchlist]` tabs, debounced search input, and `[⚙️]` gear button wired to `on_open_settings`.
- Unified Settings & 2-Step Onboarding: `crates/frontend/src/components/settings/` and `crates/frontend/src/components/onboarding.rs` implement 2-step setup (Providers -> TMDB Key with optional skip), catalog sync status display, and manual "Sync Now" trigger.
- Settings UI Hotfix (T08): `crates/frontend/style/main.css` expands `.settings-card` to 800px max-width, introduces 85vh max-height with vertical scrolling, and refines `.provider-toggle-grid` to allow a responsive 2-to-3 column layout for UK providers.

### 2.2 Interface Contracts (RE-29)
- `CatalogStore`:
  - `async fn search_shows(&self, query: &str) -> Result<Vec<ShowSearchResult>, EngineError>`
  - `async fn get_catalog_stats(&self) -> Result<CatalogStats, EngineError>`
  - `async fn get_sync_metadata(&self, key: &str) -> Result<Option<String>, EngineError>`
  - `async fn set_sync_metadata(&self, key: &str, value: &str) -> Result<(), EngineError>`
  - `async fn rebuild_index(&self) -> Result<(), EngineError>`
- `TmdbSeeder`:
  - `async fn sync_catalog(&self, store: &dyn CatalogStore, force: bool) -> Result<SyncOutcome, EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct ShowSearchResult { pub id: String, pub title: String, pub original_title: Option<String>, pub poster_path: Option<String>, pub overview: Option<String>, pub release_year: Option<String> }`
  - `pub struct CatalogStats { pub total_shows: usize, pub last_synced_dump_date: Option<String>, pub last_sync_timestamp: Option<u64>, pub sync_status: String }`
  - `pub enum SyncOutcome { Updated { shows_indexed: usize }, SkippedUpToDate, OfflineDeferred }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore` | Real impl: `engine/src/sqlite/catalog.rs` | Test double: `engine/src/mock.rs`
- Network I/O (TMDB Ingestion): Trait: `TmdbSeeder` | Real impl: `engine/src/tmdb/seeder.rs` | Test double: `engine/src/tmdb/mock.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Search & Catalog Endpoints (`GET /api/v1/shows/search`, `GET /api/v1/catalog/status`, `POST /api/v1/catalog/sync`):
  - Parent Mount File: `crates/backend/src/lib.rs` (registered via `crates/backend/src/state.rs` and `crates/backend/src/routes/mod.rs`)
  - Mount Point / Shell: Axum Router
  - Route: `/api/v1/shows/search`, `/api/v1/catalog/status`, `/api/v1/catalog/sync`
  - Call-Chain Trace: `Axum App Router -> routes::catalog::search_handler -> CatalogStore::search_shows -> SQLite FTS5`
  - Event / Trigger: Client HTTP requests.
- Header Search Bar & Navigation:
  - Parent Mount File: `crates/frontend/src/components/header.rs`
  - Mount Point / Shell: Header Top Bar
  - Call-Chain Trace: `App Root -> Header -> SearchInput -> 250ms debounce -> GET /api/v1/shows/search -> SearchDropdown`
  - Event / Trigger: User types in search input or clicks `[⚙️]` gear button.
- Unified Settings Modal & 2-Step Onboarding:
  - Parent Mount File: `crates/frontend/src/components/mod.rs`
  - Mount Point / Shell: Modal Overlay
  - Call-Chain Trace: `App Root -> click [⚙️] -> toggle show_settings -> SettingsModal (providers, key, sync status & trigger)`
  - Event / Trigger: First-run unconfigured state or header gear click.
- Settings UI Hotfix (T08):
  - Parent Mount File: `crates/frontend/style/main.css`

### 2.5 Hyrum's Law Awareness
- The 250ms debounce on frontend search input assumes SQLite FTS5 queries execute in <10ms to prevent state thrashing.
- TMDB dumps are cumulative daily snapshots compressed with gzip (`.json.gz`), requiring wire decompression before line-delimited JSON parsing.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx` with sqlite feature, `reqwest`, `leptos`).
- `flate2 = { version = "1.0", default-features = false, features = ["rust_backend"] }`: Required for pure Rust streaming decompression of TMDB cumulative `.json.gz` export dumps without external C library dependencies.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Sub-10ms Offline Search]: GIVEN network disconnected and 10,000 titles in `shows_fts`, WHEN user searches "Sherlock", THEN results SHALL return in < 10 milliseconds.
- [Special Character Query Sanitization]: GIVEN a user query containing quotes or colons "Doctor: Who", WHEN the query is sanitized, THEN FTS5 executes safely without syntax errors.
- [Offline Startup Resilience]: GIVEN the network is disconnected on application boot, WHEN the seeder worker executes, THEN it logs a warning, sets status to OfflineDeferred, and the application boots successfully without errors.
- [24-Hour Freshness Throttle]: GIVEN a successful sync occurred less than 24 hours ago, WHEN the application boots without manual force, THEN the seeder worker skips downloading the export dump.
- [Smart Cumulative Snapshot Resolution]: GIVEN today's export file returns 404 because it has not yet generated, WHEN the seeder runs, THEN it falls back to yesterday's snapshot date and populates the database.
- [Gzip Compressed Dump Ingestion]: GIVEN a TMDB cumulative export endpoint returning a gzip-compressed `.json.gz` archive, WHEN the seeder fetches the dump, THEN it SHALL decompress the binary stream and parse the valid show records into the catalog.
- [Manual Sync Now Override]: GIVEN a catalog synced recently, WHEN the user clicks "Sync Now" in Settings, THEN the system bypasses the 24-hour throttle and executes synchronization immediately.
- [2-Step Onboarding Completion]: GIVEN an unconfigured app, WHEN user completes Step 1 (providers) and Step 2 (TMDB key), THEN the onboarding overlay SHALL close and persist both settings atomically.
- [Optional TMDB Key Onboarding]: GIVEN Step 2 of onboarding, WHEN user clicks "Skip for now", THEN onboarding SHALL complete, saving active providers and marking setup complete.
- [Responsive Modal Flow]: GIVEN the unified Settings Modal is opened, WHEN the viewport is narrower than 800px, THEN the grid SHALL gracefully collapse columns, AND if content exceeds 85vh, the modal SHALL scroll internally without extending beyond the screen.

### 3.2 Provable Properties (Invariants)
- P-1 (Search Latency Bounds): Local SQLite FTS5 queries SHALL complete in < 10ms.
- P-2 (Local Cache Consistency): Every show record in `shows` table SHALL be atomically indexed in `shows_fts`.
- P-3 (24h Freshness Invariant): Automated background sync SHALL NOT download an export dump if the last successful sync was completed within 24 hours.
- P-4 (Offline Startup Safety): Network disconnection during background seeding SHALL NOT panic, fail, or abort application boot.

## 4. SUCCESS CRITERIA
- TMDB metadata is cached locally in SQLite `shows` and indexed in `shows_fts`.
- System functions completely offline when disconnected from the internet.
- Background worker enforces 24-hour throttle and smart date fallback.
- Header renders clean `[Home] [Watchlist] [Search] [⚙️]` layout.
- First-run onboarding allows optional TMDB key configuration.
- Settings modal displays sync status and provides manual "Sync Now" trigger.
- Settings modal prevents vertical overflow by scrolling internally and utilizing a multi-column grid layout for providers.
- All quality gates pass cleanly without file line limit breaches.
