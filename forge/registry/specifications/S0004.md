# S0004: Local-First Catalog & Sub-10ms Tier 1 FTS5 Search

## 1. STATEMENT OF INTENT
- INTENT: Implement instant offline title search and catalog indexing end-to-end via SQLite FTS5, background TMDB daily archive seeding, and Leptos predictive search UI.
- SCOPE: `shows` & `shows_fts` SQLite table migrations, daily archive seeder background worker, `GET /api/v1/shows/search?q=<query>&live=<bool>` REST API endpoint, and Leptos top navigation search bar with live API toggle switch.
- GOAL: Achieve sub-10ms title search latency completely offline, with live API fallback toggle for unindexed titles.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 FTS5 Indexing & Archive Seeding
- Ubiquitous: The engine SHALL maintain a local SQLite FTS5 virtual table (`shows_fts`) indexing show titles, original titles, and overview descriptions.
- Event-driven: WHEN `warpstream` launches or when the local index is older than 24 hours, the background sync worker SHALL stream the TMDB daily compressed archive dump (`tv_series_ids_MM_DD_YYYY.json.gz`) to seed global titles into `shows_fts`.
- State-driven: WHILE network connectivity is offline, the backend search API (`GET /api/v1/shows/search`) SHALL execute queries exclusively against local SQLite `shows_fts` in < 10ms.
- Unwanted: IF archive download fails or corrupts during extraction, the engine SHALL log a warning, preserve existing database search entries, and set retry metadata without crashing.

### 2.2 Predictive Search Bar & Live Toggle UI
- Event-driven: WHEN the user types into the Leptos search bar, the UI SHALL debounce input (300ms) and issue a predictive search request to `GET /api/v1/shows/search`.
- Optional: WHERE the user enables the "Live Search" header toggle switch, the search API SHALL query external TMDB/TVMaze APIs directly for real-time discovery.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Instant Offline Search]: GIVEN network disconnected and 50,000 titles indexed in `shows_fts`, WHEN searching "Doctor Who", THEN search results SHALL be returned in < 10 milliseconds.
- [Live Search Fallback Toggle]: GIVEN "Live Search" toggle enabled, WHEN searching a brand-new unindexed series, THEN the system SHALL query live TMDB API and display results with a "Live" badge.
- [Corrupt Archive Recovery]: GIVEN a partially downloaded archive file, WHEN seeder runs, THEN corrupt entries SHALL be rejected, valid entries retained, and no database lock error thrown.

### 3.2 Provable Properties (Invariants)
- P-1 (Search Latency Bounds): Local SQLite FTS5 queries SHALL execute within a 10ms execution budget.
- P-2 (FTS Consistency Invariant): Every entry inserted into `shows` table SHALL be atomically indexed in `shows_fts`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party web scraping, torrent search.

### 4.2 Technical Constraints (RE-35)
- SQLite FTS5 extension.
- `flate2` / `serde_json` for background archive JSON streaming.

### 4.3 Architectural Rationale
- Selected Approach: End-to-end vertical thin slice connecting SQLite FTS5 table, Axum search endpoint, and Leptos predictive search component.
- Alternatives Considered: On-demand live API search only (discarded due to network latency, rate limits, and offline failure).
- Expected Consequences: Requires ~2-5MB disk storage for local FTS5 database index.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Local FTS search responds in < 10ms.
- Leptos top navigation search bar displays predictive results as user types.
- All quality gates pass cleanly.
