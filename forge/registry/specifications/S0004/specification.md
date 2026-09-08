# S0004: Local-First Catalog & Sub-10ms Tier 1 FTS5 Search

## 1. STATEMENT OF INTENT
- INTENT: Implement instant offline title search and catalog indexing end-to-end via SQLite FTS5, background TMDB daily archive seeding, and Leptos predictive search UI.
- SCOPE: `shows` and `shows_fts` SQLite table migrations, daily archive seeder background worker, `GET /api/v1/shows/search?q=<query>&live=<bool>` REST API endpoint, and Leptos top navigation search bar with live API toggle switch.
- GOAL: Achieve sub-10ms title search latency completely offline, with live API fallback toggle for unindexed titles.
- CLOSED LOOP (RE-79): User inputs search query in top navigation bar -> Query `shows_fts` in SQLite (or TMDB fallback) via `/api/v1/shows/search` -> Rank results by BM25 match score -> Display interactive predictive search dropdown with show cards and instant navigation.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL maintain a local SQLite FTS5 virtual table (`shows_fts`) indexing show titles, original titles, and overview descriptions.
- Event-driven: WHEN `warpstream` launches or when the local index is older than 24 hours, the background sync worker SHALL stream the TMDB daily compressed archive dump (`tv_series_ids_MM_DD_YYYY.json.gz`) to seed global titles into `shows_fts`.
- State-driven: WHILE network connectivity is offline, the backend search API (`GET /api/v1/shows/search`) SHALL execute queries exclusively against local SQLite `shows_fts` in under 10 milliseconds.
- Optional: WHERE the user enables the "Live Search" toggle switch, the search API SHALL query external TMDB/TVMaze APIs directly for real-time discovery of unindexed titles.
- Unwanted: IF archive download fails or corrupts during extraction, the engine SHALL log a warning, preserve existing database search entries, and set retry metadata without crashing.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the application launches for the first time, the system SHALL initialize the `shows_fts` schema and initiate background catalog seeding.
- Ubiquitous: The system SHALL provide persistent access via the global navigation header to perform catalog searches across all application views.
- State-driven: WHILE typing in the search input, the system SHALL display search mode indicators (Local vs Live) and active loading spinners during remote fallback queries.
- Unwanted: IF search index corruption occurs or query execution fails, the system SHALL display an actionable error message and provide a manual "Rebuild Search Index" button in Settings.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability at the global navigation header (`/`) via a sticky search bar visible on all routes.
- State-driven: WHILE the search input is empty, the system SHALL display a subtle "Search shows..." placeholder and no dropdown overlay.
- State-driven: WHILE executing an asynchronous live fallback query, the system SHALL display a shimmering skeleton loader in the dropdown.
- Event-driven: WHEN the search results update, the system SHALL render a populated dropdown overlay containing poster thumbnails, release years, and a "Live" badge if the result came from an external API.
- Unwanted: IF the search fails (e.g. database locked or API rate limit), the system SHALL display an inline error message within the dropdown offering a "Retry" or "Rebuild Index" action.
- Optional Wireframe / Mock:
  ```text
  +---------------------------------------------------+
  |  [WarpStream]         [ Search...      ] [Live?]  |
  |                       +----------------------+    |
  |                       | [Poster] Doctor Who  |    |
  |                       | [Poster] Dr. House   |    |
  |                       +----------------------+    |
  +---------------------------------------------------+
  ```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and the web UI opens in the browser.
2. Step 2 (Navigation): User clicks the search input in the global navigation header.
3. Step 3 (Initial Observation): User observes the "Search shows..." empty state placeholder.
4. Step 4 (Execution): User types "Doctor Who".
5. Step 5 (Final Observation): User observes a dropdown overlay populate instantly (<10ms) with matching show cards.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Instant Offline Search]: GIVEN network disconnected and 50,000 titles indexed in `shows_fts`, WHEN searching "Doctor Who", THEN search results SHALL be returned in < 10 milliseconds.
- [Live Search Fallback Toggle]: GIVEN "Live Search" toggle enabled, WHEN searching a brand-new unindexed series, THEN the system SHALL query live TMDB API and display results with a "Live" badge.
- [Corrupt Archive Recovery]: GIVEN a partially downloaded archive file, WHEN seeder runs, THEN corrupt entries SHALL be rejected, valid entries retained, and no database lock error thrown.
- [Index Rebuild Action]: GIVEN a corrupted search index, WHEN user clicks "Rebuild Search Index" in Settings, THEN the engine SHALL drop, recreate, and re-seed `shows_fts` successfully.

### 3.2 Provable Properties (Invariants)
- P-1 (Search Latency Bounds): Local SQLite FTS5 queries SHALL execute within a 10ms execution budget.
- P-2 (FTS Consistency Invariant): Every entry inserted into `shows` table SHALL be atomically indexed in `shows_fts`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party web scraping, torrent search, or unindexed pirate database ingestion.

### 4.2 Technical Constraints (RE-35)
- SQLite FTS5 extension bundled with `sqlx`.
- `flate2` and `serde_json` for streaming background archive dumps.

### 4.3 Architectural Rationale
- Selected Approach: SQLite FTS5 full-text search index combined with debounced Leptos reactive search signals and Axum REST endpoints.
- Alternatives Considered: On-demand live API search only (discarded due to network latency, rate limits, and failure when offline).
- Expected Consequences: Requires ~5-15MB local disk storage for seeded FTS5 index.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Local FTS search responds in < 10ms with accurate title matches.
- Leptos top navigation search bar displays predictive results with live/local toggle switch.
- All quality gates pass cleanly.