# B002: Top-N Popularity Metadata Prefetch & Live Search Enrichment

## 1. OBJECTIVE
- INTENT: Enrich the raw daily export index with rich artwork (posters), release years, and synopsis descriptions for top popular series and live search queries, providing immediate visual feedback in the search dropdown, fulfilling Specification S0004.
- GOAL: Deliver instant visual feedback with real 2:3 poster thumbnails and release years in search results by prefetching the top 200 most popular shows in the background and performing non-blocking live search enrichment when online.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0004-B002 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core (`crates/engine/src/pure/search_enrichment.rs`): Merges local FTS5 search matches with TMDB live search responses, formatting high-res CDN poster URLs (`https://image.tmdb.org/t/p/w185/...`) and parsing 4-digit release years.
- Top-N Prefetch Worker (`crates/engine/src/tmdb/prefetch.rs`): Background task that queries SQLite for the top 200 shows by popularity lacking posters, hydrates their metadata via TMDB with strict rate-limiting (max 4 req/sec), and updates `shows` and `shows_fts`.
- Live Hybrid Search Engine (`crates/backend/src/routes/catalog.rs`): When `GET /api/v1/shows/search?q=...` is queried, it serves local FTS5 results in <10ms and, if any matches lack poster artwork and a TMDB key is present, enriches and persists them asynchronously.
- Rich Search Dropdown UI (`crates/frontend/src/components/header/search.rs`): Renders 2:3 poster thumbnails, title, and release year tag in the dropdown, with shimmering thumbnail placeholders during loading.

### 2.2 Interface Contracts (RE-29)
- `CatalogEnricher` Trait (`crates/engine/src/traits.rs`):
  - `async fn prefetch_top_popular(&self, store: &dyn CatalogStore, limit: usize) -> Result<PrefetchOutcome, EngineError>`
  - `async fn enrich_query(&self, query: &str, store: &dyn CatalogStore) -> Result<Vec<ShowSearchResult>, EngineError>`
- `CatalogStore` Extensions (`crates/engine/src/traits.rs`):
  - `async fn get_unhydrated_popular_shows(&self, limit: usize) -> Result<Vec<String>, EngineError>`
  - `async fn update_show_metadata(&self, id: &str, poster_url: Option<&str>, release_year: Option<u32>, overview: Option<&str>) -> Result<(), EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct PrefetchOutcome { pub shows_enriched: usize, pub skipped: usize, pub is_throttled: bool }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore` | Real impl: `engine/src/sqlite/catalog.rs` | Test double: `engine/src/mock.rs`
- Network I/O (TMDB API): Trait: `CatalogEnricher` | Real impl: `engine/src/tmdb/prefetch.rs` | Test double: `engine/src/tmdb/mock_enricher.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Top-N Background Worker:
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: Spawned as a background Tokio task after initial seeder completes.
  - Call-Chain Trace: `App Boot (main.rs) -> TmdbExportSeeder::sync_catalog -> CatalogEnricher::prefetch_top_popular -> SQLite Update`
  - Event / Trigger: First-run database initialization or successful daily export sync.
- Search Dropdown Overlay:
  - Parent Mount File: `crates/frontend/src/components/header.rs`
  - Mount Point / Shell: Header Search Input Dropdown
  - Call-Chain Trace: `Header -> SearchInput -> GET /api/v1/shows/search -> SearchDropdown with Poster Thumbnails`
  - Event / Trigger: User types 2+ characters in search bar.

### 2.5 Hyrum's Law Awareness
- Prefetch worker rate-limits requests to 4 per second (250ms spacing) to stay safely beneath TMDB's 40 req/10s rate limit.
- If network disconnects during prefetch, the worker yields silently without interrupting local search or logging excessive errors.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `tokio`, `leptos`). No new unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Top-200 Popularity Prefetch]: GIVEN a freshly seeded catalog with 185k titles, WHEN the prefetch worker runs, THEN the top 200 most popular titles SHALL have posters and release years stored in SQLite.
- [Sub-10ms Local Search Preservation]: GIVEN search query with active prefetching, WHEN user searches, THEN local SQLite results SHALL still return in under 10 milliseconds.
- [Offline Prefetch Graceful Suspension]: GIVEN network disconnected mid-prefetch, WHEN next show is requested, THEN worker SHALL pause without panicking or marking catalog corrupt.
- [Live Search Poster Backfill]: GIVEN an unhydrated show matching a search query, WHEN online with TMDB key, THEN poster artwork and release year SHALL be fetched and updated in SQLite.
- [Poster Artwork Fallback]: GIVEN a title with no poster on TMDB, WHEN rendered in the search dropdown, THEN a clean minimalist typography silhouette SHALL be rendered.

### 3.2 Provable Properties (Invariants)
- P-1 (Rate Limit Adherence): The prefetch worker SHALL never exceed 4 remote HTTP requests per second.
- P-2 (Local Performance Guarantee): Background enrichment SHALL never delay local FTS5 search responses beyond 10 milliseconds.
- P-3 (Offline Safety): Disconnected network SHALL never cause background prefetch to panic or fail application startup.

## 4. SUCCESS CRITERIA
- Top 200 popular series in SQLite have valid poster URLs and release years populated.
- Search dropdown renders 2:3 poster thumbnails and release year badges alongside title text.
- Search query latency remains strictly below 10ms.
- All quality gates pass cleanly.
