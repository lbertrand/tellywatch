# S0004: Local-First Catalog, Sub-10ms FTS5 Search & Navigation Overhaul

## 1. STATEMENT OF INTENT
- INTENT: Implement sub-10ms offline title search via SQLite FTS5, cache TMDB show metadata locally with local-first offline resilience and 24-hour freshness throttling, streamline top navigation to a lean 2-tab + search bar + settings gear layout, and upgrade first-run onboarding into a friendly 2-step setup with an optional TMDB key.
- SCOPE: `shows`, `shows_fts`, and `catalog_sync_metadata` SQLite tables, local TMDB cumulative catalog cache with 24h cooldown, `GET /api/v1/shows/search?q=<query>`, `GET /api/v1/catalog/status`, and `POST /api/v1/catalog/sync` REST endpoints, top navigation header refactoring (`[Home] [Watchlist] [Search] [⚙️]`), unified settings modal/view via gear icon, and 2-step onboarding flow with optional TMDB API key skip.
- GOAL: Deliver instant local catalog search while caching TMDB metadata into the local database, operating resiliently offline without boot crashes, removing header clutter, and simplifying settings access.
- CLOSED LOOP (RE-79): User types query in header search bar -> Query local `shows_fts` via `/api/v1/shows/search` in <10ms (with automatic background caching of TMDB metadata) -> Render lean predictive search dropdown with clean poster thumbnails -> Clicking a result navigates directly to the show.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL maintain a local SQLite `shows` table, FTS5 virtual table (`shows_fts`), and `catalog_sync_metadata` table indexing show titles, original titles, poster paths, release years, and overview descriptions.
- Event-driven: WHEN `warpstream` launches and more than 24 hours have elapsed since the last successful sync (or when the catalog index is empty), the background worker SHALL attempt to seed the latest cumulative TMDB export snapshot into the local `shows` and `shows_fts` tables.
- State-driven: WHILE the application is disconnected from the internet on startup, the background worker SHALL defer synchronization, record an offline pending status, and allow application boot to proceed without error.
- Event-driven: WHEN remote metadata is fetched from TMDB, the engine SHALL atomically upsert and index the show records into the local SQLite database and record the sync timestamp.
- State-driven: WHILE typing in the header search input, the UI SHALL debounce input by 250ms and execute queries against local `shows_fts` in under 10 milliseconds.
- Ubiquitous: The top navigation header SHALL display exclusively `[Home]`, `[Watchlist]`, an integrated search input, and a `[⚙️]` settings button—strictly omitting standalone schedule and settings tabs.
- Event-driven: WHEN the application launches unconfigured, the system SHALL present a 2-step onboarding flow: Step 1 (Select active UK streaming services) and Step 2 (Configure TMDB API key or optionally skip for now).
- Ubiquitous: The system SHALL unify UK provider management, TMDB key settings, catalog sync status presentation, and a manual "Sync Now" trigger into a single cohesive Settings hub opened via the gear icon.
- Event-driven: WHEN TMDB metadata is prefetched, the system SHALL decouple fast metadata ingestion (overview, release year, remote poster URL) from image binary downloads, persisting canonical remote URLs and `poster_cached = 0` in SQLite.
- Event-driven: WHEN an image is cached on disk, the system SHALL mark `poster_cached = 1` in SQLite and serve subsequent queries via `/api/v1/images/posters/{id}.jpg`.
- State-driven: WHILE an image is not locally cached, the system SHALL return the canonical remote TMDB URL to the frontend for direct CDN streaming.
- Event-driven: WHEN a requested local image file is missing from disk, the image endpoint SHALL issue an HTTP 307 Temporary Redirect to the remote TMDB URL and atomically reset `poster_cached = 0` in SQLite to schedule background re-download.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN first launching, the system SHALL initialize `shows`, `shows_fts`, and `catalog_sync_metadata` schemas and prompt the 2-step onboarding setup.
- Ubiquitous: The system SHALL provide persistent access via the global header to search the catalog and access settings from any route.
- State-driven: WHILE the search input has active focus, the UI SHALL display the search dropdown overlay.
- State-driven: WHILE viewing the Settings modal, the system SHALL display the current catalog index status (total shows indexed, last sync timestamp, and online/offline status).
- Event-driven: WHEN the user clicks "Sync Now" in Settings, the system SHALL trigger an immediate catalog synchronization bypassing the 24-hour throttle.
- Unwanted: IF search query execution fails or the catalog index is unpopulated due to offline first-run, the system SHALL display an actionable status message with a "Sync Catalog" option in Settings.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present the search bar persistently in the top navigation header across all routes.
- State-driven: WHILE search input is empty (Empty State), the system SHALL display "Search titles..." placeholder and hide the dropdown.
- State-driven: WHILE searching (Loading State), the system SHALL display a subtle spinner inside the search input.
- Event-driven: WHEN results match (Populated State), the system SHALL render a clean dropdown overlay containing poster thumbnails, title, and release year.
- State-driven: WHILE searching on an unseeded offline catalog (Unseeded State), the dropdown SHALL display "Catalog indexing pending internet connection".
- Unwanted: IF no results match for a populated catalog, the system SHALL display "No shows found" with a prompt to check spelling.
  Optional Wireframe / Mock:
  ```text
  +-------------------------------------------------------------+
  | [WarpStream]  [Home] [Watchlist]   [ 🔍 Search... ]     [⚙️] |
  |                                    +--------------------+   |
  |                                    | [Poster] Slow Horses|  |
  |                                    | (2022)             |   |
  |                                    | [Poster] Sherlock   |  |
  |                                    | (2010)             |   |
  |                                    +--------------------+   |
  +-------------------------------------------------------------+
  ```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots `warpstream` and completes 2-step onboarding (selecting UK providers and optionally skipping or saving TMDB key).
2. Step 2 (Navigation): User observes the streamlined header with `[Home] [Watchlist] [Search] [⚙️]`.
3. Step 3 (Initial Observation): User clicks into the search bar in the header and observes the "Search titles..." placeholder.
4. Step 4 (Execution): User types "Slow Horses" (query debounces 250ms).
5. Step 5 (Final Observation): User observes matching title cards populate in the dropdown in <10ms with poster, title, and release year, and clicking the gear icon opens the unified Settings hub showing catalog status and "Sync Now".

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Sub-10ms Offline Search]: GIVEN network disconnected and 10,000 titles in `shows_fts`, WHEN user searches "Sherlock", THEN results SHALL return in < 10 milliseconds.
- [Offline Startup Resilience]: GIVEN network disconnected on boot, WHEN the background seeder executes, THEN it SHALL record an offline pending status and application startup SHALL proceed without error.
- [24-Hour Cooldown Invariant]: GIVEN a sync was completed within the past 24 hours, WHEN the app launches without manual force, THEN the background worker SHALL skip downloading the export dump.
- [Smart Date Fallback]: GIVEN today's TMDB export file returns 404, WHEN the seeder runs, THEN it SHALL fall back to yesterday's snapshot date.
- [Optional TMDB Key Onboarding]: GIVEN Step 2 of onboarding, WHEN user clicks "Skip for now", THEN onboarding SHALL complete, saving active providers and marking setup complete.
- [Settings Sync Now Override]: GIVEN a recently synced catalog, WHEN user clicks "Sync Now" in Settings, THEN synchronization SHALL execute immediately.

### 3.2 Provable Properties (Invariants)
- P-1 (Search Latency Bounds): Local SQLite FTS5 queries SHALL complete in < 10ms.
- P-2 (Local Cache Consistency): Every show record in `shows` table SHALL be atomically indexed in `shows_fts`.
- P-3 (24h Freshness Invariant): Automated background sync SHALL NOT download an export dump if the last successful sync completed within 24 hours.
- P-4 (Offline Startup Safety): Network disconnection during background seeding SHALL NOT panic, fail, or abort application boot.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party torrent search or unindexed web scraping.
- Non-Goal: Cloud user accounts or remote synchronization of viewing progress.

### 4.2 Technical Constraints (RE-35)
- SQLite FTS5 bundled with `sqlx`.
- Leptos reactive signals for search debounce and dropdown state.
- Pure query token sanitization to prevent FTS5 syntax errors on special characters.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite caching of TMDB catalog with 24-hour freshness throttle paired with header-integrated FTS5 search and unified gear-driven settings.
- Alternatives Considered: On-the-fly HTTP queries only (discarded due to network latency, offline failure, and rate limits).
- Expected Consequences: Requires local disk storage (~5-15MB) for the seeded catalog index.

## 5. TECHNICAL DEVIATIONS
- Interim Navigation: Between S0004 and S0007, the `[Home]` tab mounts the default container while the old `[Schedule]` tab is removed from header navigation in alignment with the Vision.

## 6. SUCCESS CRITERIA
- TMDB metadata is cached locally in SQLite `shows` and indexed in `shows_fts`.
- System functions completely offline when disconnected from the network.
- Background worker enforces 24-hour throttle and smart date fallback.
- Header renders clean `[Home] [Watchlist] [Search] [⚙️]` layout.
- First-run onboarding allows optional TMDB key configuration.
- Settings modal displays sync status and provides manual "Sync Now" trigger.
- FTS5 title search responds in < 10ms with accurate matches including release year.
- Metadata prefetch runs decoupled from image downloads with 500ms pacing and remote URL CDN streaming.
- Missing local poster files automatically 307-redirect to TMDB and reset `poster_cached` to 0.
- All quality gates pass cleanly.
