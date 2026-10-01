# B004: Decoupled Catalog Metadata & Image Ingestion with Remote Fallback and Self-Healing Cache

## 1. OBJECTIVE
- INTENT: Satisfy Specification S0004 by eliminating ingestion bottlenecks during catalog synchronization, decoupling fast metadata ingestion (overview, year, remote poster URL) from heavy image downloads, streaming uncached posters directly from TMDB CDN without blocking backend threads or disk I/O, maintaining the canonical remote URL invariant in SQLite, and providing self-healing cache recovery when local image files are missing.
- GOAL: Accelerate show metadata ingestion by an order of magnitude using concurrent batched requests with a 500ms inter-batch delay, preserve canonical TMDB remote URLs in `shows.poster_url`, resolve image URLs 100% in-memory during API queries, download poster images asynchronously via an independent background image cache worker, and return HTTP 307 Temporary Redirect with an automatic `poster_cached = 0` database reset when an image route requests a missing local file.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0004-B004 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- SQLite Migrations & Store Invariants (`crates/engine/migrations/0006_shows_poster_cached.sql`, `crates/engine/migrations/0007_shows_poster_cached_index.sql`, `crates/engine/src/sqlite/catalog.rs`): Adds `poster_cached` column and index on `(poster_cached, popularity DESC)`, guarantees `shows.poster_url` strictly stores canonical remote TMDB URLs, and implements `mark_posters_cached`, `mark_posters_uncached`, and `get_raw_poster_url`.
- Decoupled Batch Prefetch Engine (`crates/engine/src/tmdb/prefetch/batch.rs`, `crates/engine/src/tmdb/prefetch/mod.rs`): Extracted batch orchestration into `batch.rs`, decoupling `prefetch_metadata` (saving overview, year, remote URL, and `poster_cached = 0`) from `cache_remote_images` (saving poster files to disk and batch-marking `poster_cached = 1`).
- Concurrent Background Workers (`crates/backend/src/worker.rs`, `crates/backend/src/main.rs`): Spawns independent `metadata_task` and `image_task` running concurrently with 500ms inter-batch pacing and atomic completion signaling, driven by configurable concurrency.
- In-Memory URL Resolution & Self-Healing Image Route (`crates/backend/src/routes/images.rs`, `crates/engine/src/sqlite/catalog.rs`): Resolves show URLs in-memory (`/api/v1/images/posters/{id}.jpg` if `poster_cached == 1`, direct TMDB CDN URL if `poster_cached == 0`). If a client requests a missing local file from `/api/v1/images/posters/{filename}`, issues a 307 Temporary Redirect to TMDB and resets `poster_cached = 0` in SQLite to schedule background re-download.
- Optimized FTS5 Triggers & Write Lock Resilience (`crates/engine/migrations/0008_optimize_shows_fts_triggers.sql`, `crates/engine/migrations/0003_shows_fts.sql`): Restricts FTS5 re-indexing strictly to `AFTER UPDATE OF title, overview`, preventing expensive full-text index rebuilds when caching poster images and eliminating multi-second write lock contention between ingestion workers.
- FTS5 Rowid Alignment & Bulk CTE Metadata Updates (`crates/engine/migrations/0009_align_shows_fts_rowid.sql`, `crates/engine/src/sqlite/catalog.rs`): Rebuilds `shows_fts` aligned to `shows.rowid`, refactors triggers to use O(1) rowid lookups rather than full-table scans, and replaces sequential update loops with bulk CTE `UPDATE FROM` statements, speeding up metadata updates by >1000x and eliminating write contention.
- Independent HTTP Client Pools & Concurrency Pacing (`crates/backend/src/worker.rs`, `crates/backend/src/main.rs`): Equips metadata and image workers with separate `reqwest::Client` connection pools and paces image downloads with asymmetric concurrency and rate delays, preventing TCP starvation, socket contention, and CDN traffic shaping.
- Image Download Progress & Cache Telemetry (`crates/shared/src/models.rs`, `crates/engine/src/sqlite/catalog.rs`, `crates/frontend/src/components/settings/catalog_status.rs`): Exposes `cached_images` and `total_images` in `CatalogStats`, renders real-time download ratios and percentages in the Settings UI, and auto-polls progress during active background downloads.
- Metadata Progress, Header Multi-Metric Display, and Catalog-Aligned Image Target (`crates/engine/src/sqlite/catalog.rs`, `crates/frontend/src/components/settings/catalog_status.rs`, `crates/frontend/src/components/header/status.rs`): Aligns `total_images` to `total_shows` (232k) for stable progress tracking, adds real-time "Metadata Enriched" status alongside image caching in Settings with active polling, and displays metadata, images, and total catalog shows in the header status pill with rich tooltip telemetry.

### 2.2 Interface Contracts (RE-29)
- `CatalogStore` Trait Extensions (`crates/engine/src/traits.rs`):
  - `async fn mark_posters_cached(&self, ids: &[String]) -> Result<(), EngineError>`
  - `async fn mark_posters_uncached(&self, ids: &[String]) -> Result<(), EngineError>`
  - `async fn get_raw_poster_url(&self, id: &str) -> Result<Option<String>, EngineError>`
  - `async fn get_shows_needing_metadata(&self, limit: usize) -> Result<Vec<ShowSearchResult>, EngineError>`
  - `async fn get_shows_needing_image_cache(&self, limit: usize) -> Result<Vec<ShowSearchResult>, EngineError>`
- `CatalogEnricher` Trait Extensions (`crates/engine/src/traits.rs`):
  - `async fn prefetch_metadata(&self, store: &dyn CatalogStore, limit: usize) -> Result<PrefetchOutcome, EngineError>`
  - `async fn cache_remote_images(&self, store: &dyn CatalogStore, image_store: &dyn ImageCacheStore, limit: usize) -> Result<PrefetchOutcome, EngineError>`
- DTO Update:
  - `ShowMetadataUpdate`: includes `pub poster_cached: Option<bool>`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore` | Real impl: `crates/engine/src/sqlite/catalog.rs` | Test double: `crates/engine/src/mock.rs`
- Filesystem I/O (Image Cache): Trait: `ImageCacheStore` | Real impl: `crates/engine/src/cache/image_store.rs` | Test double: `crates/engine/src/cache/mock_image_store.rs`
- Network I/O (TMDB API & CDN): Trait: `CatalogEnricher` | Real impl: `crates/engine/src/tmdb/prefetch/mod.rs` | Test double: `crates/engine/src/tmdb/mock_enricher.rs`
- HTTP Dispatch: Framework: `axum::Router` | Real impl: `crates/backend/src/routes/images.rs` | Test double: `axum_test::TestServer`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Image Endpoint Fallback & Self-Healing:
  - Parent Mount File: `crates/backend/src/routes/images.rs` (mounted into `crates/backend/src/lib.rs` and `crates/backend/src/main.rs`)
  - Mount Point / Shell: Axum Router at `GET /api/v1/images/posters/:filename`
  - Call-Chain Trace: `Browser/Leptos UI -> GET /api/v1/images/posters/:filename -> ImageCacheStore (missing) -> CatalogStore::get_raw_poster_url -> mark_posters_uncached -> 307 Redirect to TMDB CDN`
  - Event / Trigger: Client requests image that is missing or purged from local cache.
- Concurrent Prefetch Worker:
  - Parent Mount File: `crates/backend/src/worker.rs` (mounted into `crates/backend/src/main.rs`)
  - Mount Point / Shell: Spawned Tokio background task running metadata and image tasks concurrently.
  - Call-Chain Trace: `App Startup (main.rs) -> spawn_tmdb_prefetch_worker -> tokio::join!(metadata_task, image_task)`
  - Event / Trigger: First-run database initialization or background catalog enrichment loop.

### 2.5 Hyrum's Law Awareness
- Storing canonical remote URLs in `shows.poster_url` ensures that deleting local disk images or dropping the SQLite database never results in lost image references.
- Serving direct TMDB CDN URLs for uncached shows eliminates backend thread pool exhaustion, allowing thousands of images to be streamed without burdening the local server.
- The 307 Temporary Redirect preserves HTTP semantics, ensuring browsers check the local endpoint again once the image worker caches the asset.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `tokio`, `axum`, `leptos`). Zero new external dependencies introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Metadata Ingestion Speedup]: GIVEN 200 shows needing metadata WHEN `prefetch_metadata` executes THEN overview, release year, and remote poster URL SHALL be persisted with `poster_cached = 0` in under 2 seconds without waiting for image downloads.
- [Direct Remote CDN URL Serving]: GIVEN a show in SQLite with `poster_cached = 0` and remote `poster_url` WHEN the frontend searches or queries the show THEN the returned `poster_url` SHALL be the direct remote TMDB URL.
- [Local Cached URL Serving]: GIVEN a show in SQLite with `poster_cached = 1` WHEN the frontend searches or queries the show THEN the returned `poster_url` SHALL be `/api/v1/images/posters/{id}.jpg`.
- [Missing Local Image Self-Healing]: GIVEN a show with `poster_cached = 1` in SQLite whose local image file was deleted from disk WHEN a client requests `GET /api/v1/images/posters/{id}.jpg` THEN the server SHALL issue an HTTP 307 Temporary Redirect to the remote TMDB URL and atomically reset `poster_cached = 0` in SQLite.
- [No Poster Graceful Handling]: GIVEN a show where TMDB reports no poster path WHEN `prefetch_metadata` executes THEN `poster_cached` SHALL be set to `1` and `poster_url` set to `"none"`, preventing repeated download attempts.
- [Concurrent Worker Isolation]: GIVEN both `metadata_task` and `image_task` actively running WHEN SQLite writes occur THEN each batch SHALL execute in independent immediate transactions without database locked errors.

### 3.2 Provable Properties (Invariants)
- P-1 (Remote URL Preservation): `shows.poster_url` in SQLite SHALL strictly store canonical remote URLs (`https://...`), `NULL`, or `"none"`—never local `/api/v1/` endpoint paths.
- P-2 (Zero-Disk Search Invariant): Show search and listing queries SHALL resolve poster URLs entirely in-memory from `(poster_url, poster_cached)` without issuing filesystem `stat` or `read` calls.
- P-3 (Self-Healing Cache Invariant): Any missing local file encountered by the image endpoint SHALL immediately reset `poster_cached = 0` in SQLite.
- P-4 (Line Limit Invariant): Every source file across all crates SHALL strictly adhere to the 500-line modularity limit.

## 4. SUCCESS CRITERIA
- Database migration `0006_shows_poster_cached.sql` and `0007_shows_poster_cached_index.sql` applied successfully.
- Show metadata ingestion runs independently from image downloads with 500ms inter-batch delay.
- Frontend queries receive direct TMDB CDN URLs for uncached shows and local endpoints for cached shows.
- Missing cached files automatically trigger 307 redirects and reset `poster_cached = 0`.
- All workspace quality gates pass: strict 500-line limits, `cargo test`, `cargo clippy`, and `cargo fmt`.
