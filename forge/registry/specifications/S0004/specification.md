# S0004: Local-First Catalog, Sub-10ms FTS5 Search & Navigation Overhaul

## 1. STATEMENT OF INTENT
- INTENT: Implement sub-10ms offline title search via SQLite FTS5, cache TMDB show metadata locally into SQLite, streamline top navigation to a lean 2-tab + search bar + settings gear layout, and upgrade first-run onboarding into a friendly 2-step setup.
- SCOPE: `shows` and `shows_fts` SQLite table migrations, local TMDB catalog cache & seeding engine, `GET /api/v1/shows/search?q=<query>` REST API endpoint, top navigation header refactoring (`[Home] [Watchlist] [Search] [⚙️]`), unified settings modal/view via gear icon, and 2-step onboarding flow.
- GOAL: Deliver instant local catalog search while caching TMDB metadata into the local database, removing header clutter and simplifying settings access.
- CLOSED LOOP (RE-79): User types query in header search bar -> Query local `shows_fts` via `/api/v1/shows/search` in <10ms (with automatic background caching of TMDB metadata) -> Render lean predictive search dropdown with clean poster thumbnails -> Clicking a result navigates directly to the show.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL maintain a local SQLite `shows` table and FTS5 virtual table (`shows_fts`) indexing show titles, original titles, poster paths, and overview descriptions.
- Event-driven: WHEN `warpstream` launches or when the catalog index is empty, the background worker SHALL stream and seed the TMDB daily export dump into the local `shows` and `shows_fts` tables.
- Event-driven: WHEN remote metadata is fetched from TMDB, the engine SHALL atomically upsert and index the show records into the local SQLite database.
- State-driven: WHILE typing in the header search input, the UI SHALL debounce input by 250ms and execute queries against local `shows_fts` in under 10 milliseconds.
- Ubiquitous: The top navigation header SHALL display exclusively `[Home]`, `[Watchlist]`, an integrated search input, and a `[⚙️]` settings button—strictly omitting standalone schedule and settings tabs.
- Event-driven: WHEN the application launches unconfigured, the system SHALL present a 2-step onboarding flow (Step 1: Check active UK streaming services; Step 2: Configure TMDB API key).
- Ubiquitous: The system SHALL unify UK provider management, TMDB key settings, and cache management into a single cohesive Settings hub opened via the gear icon.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN first launching, the system SHALL initialize `shows` and `shows_fts` schemas and prompt the 2-step onboarding setup.
- Ubiquitous: The system SHALL provide persistent access via the global header to search the catalog from any route.
- State-driven: WHILE the search input has active focus, the UI SHALL display the search dropdown overlay.
- Unwanted: IF search query execution fails or index is missing, the system SHALL display an actionable error message with a "Rebuild Index" option in Settings.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present the search bar persistently in the top navigation header across all routes.
- State-driven: WHILE search input is empty (Empty State), the system SHALL display "Search titles..." placeholder and hide the dropdown.
- State-driven: WHILE searching (Loading State), the system SHALL display a subtle spinner inside the search input.
- Event-driven: WHEN results match (Populated State), the system SHALL render a clean dropdown overlay containing poster thumbnails, title, and release year.
- Unwanted: IF no results match, the system SHALL display "No shows found" with a prompt to check spelling.
- Optional Wireframe / Mock:
  ```text
  +-------------------------------------------------------------+
  | [WarpStream]  [Home] [Watchlist]   [ 🔍 Search... ]     [⚙️] |
  |                                    +--------------------+   |
  |                                    | [Poster] Slow Horses|   |
  |                                    | [Poster] Sherlock   |   |
  |                                    +--------------------+   |
  +-------------------------------------------------------------+
  ```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots `warpstream` and observes the streamlined header with `[Home] [Watchlist] [Search] [⚙️]`.
2. Step 2 (Navigation): User clicks into the search bar in the header.
3. Step 3 (Initial Observation): User observes the "Search titles..." placeholder.
4. Step 4 (Execution): User types "Slow Horses".
5. Step 5 (Final Observation): User observes matching title cards populate in the dropdown in <10ms, and clicking gear icon opens the unified Settings hub.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Sub-10ms Offline Search]: GIVEN network disconnected and 10,000 titles in `shows_fts`, WHEN user searches "Sherlock", THEN results SHALL return in < 10 milliseconds.
- [Local DB Metadata Ingestion]: GIVEN a remote TMDB title fetch, WHEN the response arrives, THEN the show metadata SHALL be persisted into local SQLite `shows` and `shows_fts` tables atomically.
- [Settings Gear Interaction]: GIVEN any active view, WHEN user clicks the gear icon `[⚙️]`, THEN the unified Settings modal SHALL open displaying both subscription toggles and TMDB key fields.
- [2-Step Onboarding Completion]: GIVEN an unconfigured app, WHEN user completes Step 1 (providers) and Step 2 (TMDB key), THEN the onboarding overlay SHALL close and persist both settings atomically.

### 3.2 Provable Properties (Invariants)
- P-1 (Search Latency Bounds): Local SQLite FTS5 queries SHALL complete in < 10ms.
- P-2 (Local Cache Consistency): Every show record in `shows` table SHALL be atomically indexed in `shows_fts`.
- P-3 (Navigation Simplicity Invariant): Header navigation SHALL contain at most two view tabs (`[Home]`, `[Watchlist]`).

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party torrent search or unindexed web scraping.

### 4.2 Technical Constraints (RE-35)
- SQLite FTS5 bundled with `sqlx`.
- Leptos reactive signals for search debounce and dropdown state.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite caching of TMDB catalog paired with header-integrated FTS5 search and unified gear-driven settings.
- Alternatives Considered: On-the-fly HTTP queries only (discarded due to network latency, offline failure, and rate limits).
- Expected Consequences: Requires local disk storage (~5-15MB) for the seeded catalog index.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- TMDB metadata is cached locally in SQLite `shows` and indexed in `shows_fts`.
- Header renders clean `[Home] [Watchlist] [Search] [⚙️]` layout.
- FTS5 title search responds in < 10ms with accurate matches.
- All quality gates pass cleanly.