# B003: Catalog Sync Concurrency Lock, Smart Delta Ingestion & Reactive Status UI

## 1. OBJECTIVE
- INTENT: Satisfy Specification S0004 by eliminating concurrent SQLite write lock contention during catalog seeding, preventing HTTP 500 crashes, accelerating daily re-syncs via in-memory delta diffing and adult filtering, ordering catalog hydration by genuine TMDB popularity, decoupling live search enrichment from blocking network I/O, and providing real-time synchronization feedback in the Settings UI.
- GOAL: Eliminate SQLite database locked errors by configuring a 30-second busy timeout, protecting sync operations with an atomic concurrency flag returning HTTP 409 Conflict on overlap, indexing TMDB popularity scores to hydrate genuine top popular series first, non-blocking search enrichment preserving sub-10ms query latency, and dynamically greying out the "Sync Now" button with live polling while synchronization is active.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0004-B003 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Parser Core (`crates/engine/src/pure/daily_export.rs`): Extends DailyExportParser to parse `adult: bool` and `popularity: f64`, filtering adult titles during streaming parse.
- Engine Store & Delta Engine (`crates/engine/src/sqlite/catalog.rs`, `crates/engine/src/sqlite/mod.rs`, `crates/engine/migrations/0004_shows_popularity.sql`): Configures 30-second SQLite `busy_timeout`, applies popularity schema migration, introduces `get_existing_show_titles` for fast delta diffing, updates `get_unhydrated_popular_shows` to order by `popularity DESC`, and optimizes `upsert_shows` with 500-row batch chunking, `yield_now()` suspension, and conditional `WHERE shows.title != excluded.title` guards to prevent redundant FTS5 trigger execution.
- Seeder, Prefetcher & Axum Shell Concurrency Layer (`crates/engine/src/tmdb/seeder.rs`, `crates/engine/src/tmdb/prefetch.rs`, `crates/backend/src/state.rs`, `crates/backend/src/routes/catalog.rs`, `crates/shared/src/models.rs`): Encapsulates an `Arc<AtomicBool>` sync flag across backend state and `TmdbExportSeeder`, guards `POST /api/v1/catalog/sync` against concurrent executions with HTTP 409 Conflict, exposes `is_syncing: bool` via `GET /api/v1/catalog/status`, makes `enrich_query` non-blocking via asynchronous background poster download tasks, and records sentinels for 404 prefetch results.
- Reactive Status UI (`crates/frontend/src/components/settings/catalog_status.rs`): Connects `CatalogStatusCard` to server `is_syncing` state, disables/greys out the "Sync Now" button with a spinner during sync, and initiates interval polling until synchronization completes.

### 2.2 Interface Contracts (RE-29)
- `CatalogStore` Trait Extensions (`crates/engine/src/traits.rs`):
  - `async fn get_existing_show_titles(&self) -> Result<std::collections::HashMap<String, String>, EngineError>`
- Shared Models (`crates/shared/src/models.rs`):
  - `ShowSearchResult`: `#[serde(default)] pub popularity: Option<f64>`
  - `CatalogStatusResponse`: `pub is_syncing: bool` (defaulting to `false`)
- REST API Endpoints:
  - `GET /api/v1/catalog/status`: Returns `CatalogStatusResponse` including `is_syncing: true/false`.
  - `POST /api/v1/catalog/sync?force=bool`:
    - Status 200 OK: Returns `SyncResponse` when sync successfully executes.
    - Status 409 Conflict: Returns `SyncResponse { status: "conflict".to_string(), outcome: SyncOutcome::Failed("Catalog synchronization already in progress".to_string()) }` when a sync is already active.
  - `GET /api/v1/shows/search?q=query`: Returns local FTS5 matches in <10ms, decoupling remote poster downloads into background tasks.

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore` | Real impl: `crates/engine/src/sqlite/catalog.rs` | Test double: `crates/engine/src/mock.rs`
- Network I/O (TMDB Exports & Enrichment): Traits: `TmdbSeeder`, `CatalogEnricher` | Real impl: `crates/engine/src/tmdb/seeder.rs`, `crates/engine/src/tmdb/prefetch.rs` | Test double: Mock clock / injected client
- HTTP Dispatch: Framework: `axum::Router` | Real impl: `crates/backend/src/routes/catalog.rs` | Test double: `axum_test::TestServer`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Catalog Status & Sync Router:
  - Parent Mount File: `crates/backend/src/routes/mod.rs` (mounted into `crates/backend/src/lib.rs` and `crates/backend/src/main.rs`)
  - Mount Point / Shell: Axum Router at `/api/v1/catalog`
  - Route / Command: `GET /api/v1/catalog/status`, `POST /api/v1/catalog/sync`
  - Call-Chain Trace: `Application Root Entrypoint (main.rs) -> Axum Router (routes/catalog.rs) -> AppState sync flag -> TmdbExportSeeder::sync_catalog -> SqliteEngine`
  - Event / Trigger: First-run background boot seeder or manual user click in Settings
  - Visual Mock Reference: Section 2.3 in `S0004`
- Catalog Status Card UI:
  - Parent Mount File: `crates/frontend/src/components/settings/catalog_status.rs` (mounted into `crates/frontend/src/components/settings/mod.rs`)
  - Mount Point / Shell: Settings Modal Hub (`crates/frontend/src/components/settings/mod.rs`)
  - Route / Command: Settings Gear Dialog
  - Call-Chain Trace: `Header Gear Icon -> SettingsModal -> CatalogStatusCard -> GET /api/v1/catalog/status -> Reactive Button State`
  - Event / Trigger: User opens Settings modal or clicks "Sync Now"
  - Visual Mock Reference: Section 2.3 in `S0004`

### 2.5 Hyrum's Law Awareness
- SQLite `busy_timeout` gives waiting readers/writers up to 30 seconds to acquire locks before returning a `Database is locked` error.
- Skipping unchanged `(id, title)` pairs preserves any rich metadata (such as overview or poster URLs) that was previously hydrated by S0004-B002 or S0006, preventing daily exports from clobbering enriched records with NULL values.
- Background asynchronous search enrichment returns immediate results without blocking HTTP search latency, keeping search queries strictly sub-10ms.
- Ordering by `popularity DESC` ensures genuine cultural hits (*Slow Horses*, *House of the Dragon*) are prioritized for poster caching ahead of obscure entries.

### 2.6 External Dependencies (RE-35)
- Standard library (`std::sync::atomic::AtomicBool`, `std::collections::HashMap`, `std::time::Duration`) and existing workspace dependencies (`sqlx`, `tokio`, `axum`, `leptos`). No new external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Concurrent Sync Conflict Rejection]: GIVEN a catalog synchronization is currently running in the background WHEN a user sends `POST /api/v1/catalog/sync` THEN the backend SHALL return HTTP 409 Conflict with an explanatory outcome message without throwing a database locked error.
- [Reactive Disabled Sync Button]: GIVEN an active background synchronization WHEN the user opens the Settings modal THEN the "Sync Now" button SHALL be disabled with a spinner and "Syncing..." label.
- [Automatic UI Sync Recovery]: GIVEN the Settings modal is open with an active sync WHEN the background sync finishes THEN the frontend polling SHALL update the total show count, refresh the outcome badge, and re-enable the "Sync Now" button.
- [Adult Content Filtering]: GIVEN a TMDB export file containing adult entries (`"adult": true`) WHEN the export parser reads the records THEN all adult series SHALL be excluded from the parsed output.
- [Popularity-Ordered Hydration Selection]: GIVEN series with varying popularity scores in SQLite WHEN `get_unhydrated_popular_shows` runs THEN shows with the highest popularity scores SHALL be returned first.
- [Sub-10ms Search Non-Blocking Enrichment]: GIVEN un-cached posters in search results WHEN `search_shows` executes THEN results SHALL return immediately in under 10 milliseconds while background tasks download the artwork asynchronously.
- [Unchanged Row Skip & FTS Index Preservation]: GIVEN 200,000 shows already indexed in SQLite with identical titles WHEN the daily export runs THEN unchanged shows SHALL be skipped, executing zero FTS5 index update triggers for unchanged records.
- [Show Rename Delta Detection]: GIVEN an existing show in SQLite whose title changes in the TMDB export WHEN the daily export runs THEN the seeder SHALL detect the title difference and atomically update the title and FTS5 index.
- [SQLite Busy Timeout Resilience]: GIVEN an active transaction holding the SQLite write lock WHEN another query attempts to read or write THEN the connection pool SHALL wait up to 30 seconds before timing out.

### 3.2 Provable Properties (Invariants)
- P-1 (Concurrency Invariant): At most one catalog synchronization process SHALL execute concurrently across the application instance.
- P-2 (Non-Clobber Invariant): Daily export delta ingestion SHALL NOT overwrite non-empty `overview` or `poster_url` columns with NULL values for existing shows.
- P-3 (FTS5 Efficiency Invariant): FTS5 `shows_au` update triggers SHALL NOT execute for show records whose title and release year have not changed.
- P-4 (Search Latency Bounds): Live search query response times SHALL NOT exceed 10 milliseconds due to synchronous remote image downloads.
- P-5 (Popularity Invariant): Unhydrated catalog prefetch selection SHALL prioritize shows strictly in descending order of recorded popularity.

## 4. SUCCESS CRITERIA
- Manual "Sync Now" during background sync returns HTTP 409 Conflict instead of HTTP 500.
- SQLite connection pool is configured with a 30-second busy timeout.
- Settings UI greys out "Sync Now" and displays a spinner while synchronization is active.
- Unchanged shows in daily export are skipped, finishing daily re-syncs in under 5 seconds.
- Adult titles are filtered out from export ingestion.
- Shows table stores popularity and `get_unhydrated_popular_shows` orders by `popularity DESC`.
- Search query latency remains strictly below 10ms with asynchronous image downloading.
- All workspace quality gates pass cleanly.
