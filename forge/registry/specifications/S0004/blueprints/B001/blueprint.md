# B001: Local-First Catalog, Sub-10ms FTS5 Search & Navigation Overhaul

## 1. OBJECTIVE
- INTENT: Implement sub-10ms offline title search via SQLite FTS5, cache TMDB show metadata locally into SQLite, streamline top navigation to a lean 2-tab + search bar + settings gear layout, and upgrade first-run onboarding into a friendly 2-step setup.
- GOAL: Deliver instant local catalog search while caching TMDB metadata into the local database, removing header clutter and simplifying settings access, fulfilling Specification S0004.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0004 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core: `crates/engine/src/pure/fts_query.rs` sanitizes search queries to escape special characters and format token prefix searches.
- SQLite Store: `crates/engine/src/sqlite/catalog.rs` encapsulates `CatalogStore` implementation and FTS5 table interactions without inflating `sqlite.rs`.
- Ingestion Worker: `crates/engine/src/tmdb/seeder.rs` handles TMDB metadata seeding, mounted into background startup in `crates/backend/src/main.rs`.
- REST Routing: `crates/backend/src/routes/catalog.rs` provides `GET /api/v1/shows/search` and `POST /api/v1/catalog/rebuild`, registered in `crates/backend/src/lib.rs` and `state.rs`.
- Streamlined Header: `crates/frontend/src/components/header.rs` renders `[Home] [Watchlist]` tabs, debounced search input, and `[⚙️]` gear button wired to `on_open_settings`.
- Unified Settings & 2-Step Onboarding: `crates/frontend/src/components/settings/` and `crates/frontend/src/components/onboarding.rs` implement 2-step setup (Providers -> TMDB Key) and catalog re-indexing.

### 2.2 Interface Contracts (RE-29)
- `CatalogStore`:
  - `async fn search_shows(&self, query: &str) -> Result<Vec<ShowSearchResult>, EngineError>`
  - `async fn get_catalog_stats(&self) -> Result<CatalogStats, EngineError>`
  - `async fn rebuild_index(&self) -> Result<(), EngineError>`
- `TmdbSeeder`:
  - `async fn seed_catalog(&self, store: &dyn CatalogStore) -> Result<(), EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct ShowSearchResult { pub id: String, pub title: String, pub original_title: Option<String>, pub poster_path: Option<String>, pub overview: Option<String>, pub release_year: Option<String> }`
  - `pub struct CatalogStats { pub total_shows: usize }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore` | Real impl: `engine/src/sqlite/catalog.rs` | Test double: `engine/src/mock.rs`
- Network I/O (TMDB Ingestion): Trait: `TmdbSeeder` | Real impl: `engine/src/tmdb/seeder.rs` | Test double: `engine/src/tmdb/mock.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Search & Rebuild Endpoints (`GET /api/v1/shows/search`, `POST /api/v1/catalog/rebuild`):
  - Parent Mount File: `crates/backend/src/lib.rs` (registered via `crates/backend/src/state.rs` and `crates/backend/src/routes/mod.rs`)
  - Mount Point / Shell: Axum Router
  - Route: `/api/v1/shows/search`, `/api/v1/catalog/rebuild`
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
  - Call-Chain Trace: `App Root -> click [⚙️] -> toggle show_settings -> SettingsModal (providers, key, rebuild index)`
  - Event / Trigger: First-run unconfigured state or header gear click.

### 2.5 Hyrum's Law Awareness
- The 250ms debounce on the frontend search input relies on the assumption that SQLite FTS5 queries remain sub-10ms to avoid overlapping race conditions in UI state.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx` with sqlite feature, `reqwest`, `leptos`). No unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Sub-10ms Offline Search]: GIVEN network disconnected and 10,000 titles in `shows_fts`, WHEN user searches "Sherlock", THEN results SHALL return in < 10 milliseconds.
- [Special Character Query Sanitization]: GIVEN a user query containing quotes or colons "Doctor: Who", WHEN the query is sanitized, THEN FTS5 executes safely without syntax errors.
- [Local DB Metadata Ingestion]: GIVEN a remote TMDB metadata fetch, WHEN the response arrives, THEN show metadata SHALL be persisted into local SQLite `shows` and `shows_fts` tables atomically in the background.
- [Settings Gear Interaction]: GIVEN any active view, WHEN user clicks the gear icon `[⚙️]`, THEN the unified Settings modal SHALL open displaying subscription toggles, TMDB key, and rebuild index button.
- [2-Step Onboarding Completion]: GIVEN an unconfigured app, WHEN user completes Step 1 (providers) and Step 2 (TMDB key), THEN the onboarding overlay SHALL close and persist both settings atomically.
- [Rebuild Index Trigger]: GIVEN an empty or corrupted index, WHEN user triggers "Rebuild Index" from Settings, THEN the catalog store SHALL re-index titles and report updated stats.

### 3.2 Provable Properties (Invariants)
- P-1 (Search Latency Bounds): Local SQLite FTS5 queries SHALL complete in < 10ms.
- P-2 (Local Cache Consistency): Every show record in `shows` table SHALL be atomically indexed in `shows_fts`.
- P-3 (Navigation Simplicity Invariant): Header navigation SHALL contain at most two view tabs (`[Home]`, `[Watchlist]`).

## 4. SUCCESS CRITERIA
- TMDB metadata is cached locally in SQLite `shows` and indexed in `shows_fts`.
- Header renders clean `[Home] [Watchlist] [Search] [⚙️]` layout.
- FTS5 title search responds in < 10ms with accurate matches including release year.
- All quality gates pass cleanly without file line limit breaches.
