# B002: Top-N Popularity Metadata Prefetch & Live Search Enrichment

## 1. OBJECTIVE
- INTENT: Enrich the raw daily export index with rich artwork (posters), release years, and synopsis descriptions for top popular series and live search queries, and store poster binary images locally on disk (`~/.warpstream/cache/posters/`), fulfilling Specification S0004.
- GOAL: Deliver a 100% pure local-first visual experience by prefetching the top 200 most popular shows in the background, caching poster images to local disk, and serving them via local endpoint `/api/v1/images/posters/:filename` with sub-5ms latency and zero remote CDN dependency when offline.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0004-B002 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core (`crates/engine/src/pure/search_enrichment.rs`): Merges local FTS5 search matches with TMDB live search responses, resolving local image paths (`/api/v1/images/posters/{id}.jpg`) and 4-digit release years.
- Local Disk Image Store (`crates/engine/src/cache/image_store.rs`): Manages persistent storage of image assets at `~/.warpstream/cache/posters/`, providing sub-5ms disk reads and deduplicated file hashing.
- Top-N Prefetch Worker (`crates/engine/src/tmdb/prefetch.rs`): Background task that queries SQLite for the top 200 shows by popularity lacking posters, downloads image bytes to local disk with strict rate-limiting (max 4 req/sec), and updates `shows` and `shows_fts`.
- Image REST Route & Live Search Engine (`crates/backend/src/routes/images.rs`, `crates/backend/src/routes/catalog.rs`): Serves cached posters via `GET /api/v1/images/posters/:filename` directly from disk with permanent HTTP cache headers, and executes non-blocking live search enrichment.
- Rich Search Dropdown UI (`crates/frontend/src/components/header/search.rs`): Renders 2:3 poster thumbnails from local image routes, title, and release year tag in the dropdown, with shimmering thumbnail placeholders during loading.

### 2.2 Interface Contracts (RE-29)
- `ImageCacheStore` Trait (`crates/engine/src/traits.rs`):
  - `async fn get_poster_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError>`
  - `async fn save_poster_bytes(&self, filename: &str, data: &[u8]) -> Result<String, EngineError>`
  - `async fn has_poster(&self, filename: &str) -> Result<bool, EngineError>`
- `CatalogEnricher` Trait (`crates/engine/src/traits.rs`):
  - `async fn prefetch_top_popular(&self, store: &dyn CatalogStore, image_store: &dyn ImageCacheStore, limit: usize) -> Result<PrefetchOutcome, EngineError>`
  - `async fn enrich_query(&self, query: &str, store: &dyn CatalogStore, image_store: &dyn ImageCacheStore) -> Result<Vec<ShowSearchResult>, EngineError>`
- `CatalogStore` Extensions (`crates/engine/src/traits.rs`):
  - `async fn get_unhydrated_popular_shows(&self, limit: usize) -> Result<Vec<String>, EngineError>`
  - `async fn update_show_metadata(&self, id: &str, poster_url: Option<&str>, release_year: Option<u32>, overview: Option<&str>) -> Result<(), EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct PrefetchOutcome { pub shows_enriched: usize, pub skipped: usize, pub is_throttled: bool }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore` | Real impl: `engine/src/sqlite/catalog.rs` | Test double: `engine/src/mock.rs`
- Filesystem I/O (Image Cache): Trait: `ImageCacheStore` | Real impl: `engine/src/cache/image_store.rs` | Test double: `engine/src/cache/mock_image_store.rs`
- Network I/O (TMDB API & CDN): Trait: `CatalogEnricher` | Real impl: `engine/src/tmdb/prefetch.rs` | Test double: `engine/src/tmdb/mock_enricher.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Local Image Route:
  - Parent Mount File: `crates/backend/src/lib.rs` (mounted via `crates/backend/src/routes/images.rs` and `crates/backend/src/state.rs`)
  - Mount Point / Shell: Axum Router at `GET /api/v1/images/posters/:filename`
  - Call-Chain Trace: `Browser/Leptos UI -> GET /api/v1/images/posters/:filename -> ImageCacheStore::get_poster_bytes -> Local Disk (sub-5ms)`
  - Event / Trigger: UI components rendering poster `<img>` tags.
- Top-N Background Worker:
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: Spawned as a background Tokio task after initial seeder completes.
  - Call-Chain Trace: `App Boot (main.rs) -> TmdbExportSeeder::sync_catalog -> CatalogEnricher::prefetch_top_popular -> ImageCacheStore -> SQLite`
  - Event / Trigger: First-run database initialization or successful daily export sync.
- Search Dropdown Overlay:
  - Parent Mount File: `crates/frontend/src/components/header.rs`
  - Mount Point / Shell: Header Search Input Dropdown
  - Call-Chain Trace: `Header -> SearchInput -> GET /api/v1/shows/search -> SearchDropdown with Local Poster URLs`
  - Event / Trigger: User types 2+ characters in search bar.

### 2.5 Hyrum's Law Awareness
- Prefetch worker rate-limits requests to 4 per second (250ms spacing) to stay safely beneath TMDB's 40 req/10s rate limit.
- Images are stored with content hashing or show IDs to avoid redundant downloads across app restarts.
- If network disconnects during prefetch, the worker yields silently without interrupting local search or logging excessive errors.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `tokio`, `leptos`). No new unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Top-200 Popularity Prefetch & Disk Cache]: GIVEN a freshly seeded catalog with 185k titles, WHEN the prefetch worker runs, THEN the top 200 titles SHALL have posters downloaded to `~/.warpstream/cache/posters/` and local paths stored in SQLite.
- [Offline Local Poster Serving]: GIVEN network disconnected and a show previously prefetched, WHEN browser requests `/api/v1/images/posters/:filename`, THEN image bytes SHALL serve in under 5 milliseconds from local disk without hitting remote CDN.
- [Sub-10ms Local Search Preservation]: GIVEN search query with active prefetching, WHEN user searches, THEN local SQLite results SHALL still return in under 10 milliseconds.
- [Offline Prefetch Graceful Suspension]: GIVEN network disconnected mid-prefetch, WHEN next show is requested, THEN worker SHALL pause without panicking or marking catalog corrupt.
- [Live Search Poster Backfill]: GIVEN an unhydrated show matching a search query, WHEN online with TMDB key, THEN poster artwork SHALL be downloaded to disk and updated in SQLite.
- [Poster Artwork Fallback]: GIVEN a title with no poster on TMDB, WHEN rendered in the search dropdown, THEN a clean minimalist typography silhouette SHALL be rendered.

### 3.2 Provable Properties (Invariants)
- P-1 (Pure Local-First Image Delivery): Once an image is cached, subsequent requests SHALL serve 100% from local disk with zero network requests.
- P-2 (Rate Limit Adherence): The prefetch worker SHALL never exceed 4 remote HTTP requests per second.
- P-3 (Local Performance Guarantee): Background enrichment SHALL never delay local FTS5 search responses beyond 10 milliseconds.
- P-4 (Offline Safety): Disconnected network SHALL never cause background prefetch or local image serving to panic or fail application startup.

## 4. SUCCESS CRITERIA
- Top 200 popular series in SQLite have valid local poster paths and release years populated.
- Poster images are stored persistently in `~/.warpstream/cache/posters/` and serve in < 5ms.
- Search dropdown renders 2:3 poster thumbnails and release year badges alongside title text.
- Search query latency remains strictly below 10ms.
- All quality gates pass cleanly.
