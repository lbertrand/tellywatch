# B001: Local-First Catalog, Sub-10ms FTS5 Search & Navigation Overhaul

## 1. OBJECTIVE
- INTENT: Implement sub-10ms offline title search via SQLite FTS5, cache TMDB show metadata locally into SQLite, streamline top navigation to a lean 2-tab + search bar + settings gear layout, and upgrade first-run onboarding into a friendly 2-step setup.
- GOAL: Deliver instant local catalog search while caching TMDB metadata into the local database, removing header clutter and simplifying settings access, fulfilling Specification S0004.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint introduces a background async worker to seed TMDB daily export dumps into local SQLite `shows` and `shows_fts` tables. A new `/api/v1/shows/search` endpoint exposes this index. The frontend Leptos application is updated to include a reactive search bar in the header, and the Settings modal is expanded to unify provider and TMDB key management.

### 2.2 Interface Contracts (RE-29)
- `CatalogStore`:
  - `async fn search_shows(&self, query: &str) -> Result<Vec<ShowSearchResult>, EngineError>`
  - `async fn get_catalog_stats(&self) -> Result<CatalogStats, EngineError>`
- `TmdbSeeder`:
  - `async fn seed_daily_export(&self, db: &sqlx::SqlitePool) -> Result<(), EngineError>`
- DTOs (in `shared/src/models.rs`):
  - `pub struct ShowSearchResult { pub id: String, pub title: String, pub original_title: Option<String>, pub poster_path: Option<String>, pub overview: Option<String> }`
  - `pub struct CatalogStats { pub total_shows: usize }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore` | Real impl: `engine/src/sqlite.rs` | Test double: `engine/src/mock.rs`
- Network I/O (TMDB Dump Download): Trait: `TmdbSeeder` | Real impl: `engine/src/tmdb/seeder.rs` | Test double: `engine/src/tmdb/mock.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Search Endpoint (`GET /api/v1/shows/search`):
  - Parent Mount File: `crates/backend/src/handlers/mod.rs`
  - Route: `/api/v1/shows/search`
  - Call-Chain Trace: `Axum App Router -> handlers::catalog::search -> CatalogStore -> SQLite FTS5`
- Header Search Bar:
  - Parent Mount File: `crates/frontend/src/components/header/nav.rs`
  - Call-Chain Trace: `App Root -> Header -> SearchInput -> GET /api/v1/shows/search`
  - Event / Trigger: User types in the input with 250ms debounce.
- Unified Settings Modal:
  - Parent Mount File: `crates/frontend/src/app.rs`
  - Mount Point: Global root overlay state triggered by `[⚙️]` in header.
  - Call-Chain Trace: `App Root -> Header -> click [⚙️] -> toggle global settings_modal state -> SettingsModal (grid + view)`

### 2.5 Hyrum's Law Awareness
- The 250ms debounce on the frontend search input relies on the assumption that SQLite FTS5 queries remain sub-10ms to avoid overlapping race conditions in the UI state.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (e.g., `sqlx` with `sqlite` feature, `leptos`) will be utilized. No new dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Sub-10ms Offline Search]: GIVEN network disconnected and 10,000 titles in `shows_fts`, WHEN user searches "Sherlock", THEN results SHALL return in < 10 milliseconds.
- [Local DB Metadata Ingestion]: GIVEN a remote TMDB daily export fetch, WHEN the response arrives, THEN the show metadata SHALL be persisted into local SQLite `shows` and `shows_fts` tables atomically in the background.
- [Settings Gear Interaction]: GIVEN any active view, WHEN user clicks the gear icon `[⚙️]`, THEN the unified Settings modal SHALL open displaying both subscription toggles and TMDB key fields.
- [2-Step Onboarding Completion]: GIVEN an unconfigured app, WHEN user completes Step 1 (providers) and Step 2 (TMDB key), THEN the onboarding overlay SHALL close and persist both settings atomically.

### 3.2 Provable Properties (Invariants)
- P-1 (Search Latency Bounds): Local SQLite FTS5 queries SHALL complete in < 10ms.
- P-2 (Local Cache Consistency): Every show record in `shows` table SHALL be atomically indexed in `shows_fts`.
- P-3 (Navigation Simplicity Invariant): Header navigation SHALL contain at most two view tabs (`[Home]`, `[Watchlist]`).

## 4. SUCCESS CRITERIA
- TMDB metadata is cached locally in SQLite `shows` and indexed in `shows_fts`.
- Header renders clean `[Home] [Watchlist] [Search] [⚙️]` layout.
- FTS5 title search responds in < 10ms with accurate matches.
- All quality gates pass cleanly.
