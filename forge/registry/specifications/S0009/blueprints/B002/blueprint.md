# B002: Symmetrical Prefetching Engine & Status Index Pacing

## 1. OBJECTIVE
- INTENT: Satisfy S0009 by aligning ingestion and caching worker lifecycles into a symmetrical status state machine directly on `shows`, eliminating filesort query overhead via composite pacing indexes.
- GOAL: Eliminate infinite retry loops for dead shows and images via symmetrical tri-state status flags (`0: Pending`, `1: Completed/Cached`, `2: Unavailable/404`), guarantee sub-1ms query execution via composite covering indexes `(metadata_status, popularity DESC)` and `(poster_status, popularity DESC)`, and synchronize frontend status signals to prevent bouncing UI metrics.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
- Migration `0012_shows_status_pacing.sql`: Renames `metadata_cached` to `metadata_status` and `poster_cached` to `poster_status` on `shows`. Drops legacy single-column indexes and adds composite covering indexes on `(metadata_status, popularity DESC)` and `(poster_status, popularity DESC)`.
- `crates/engine/src/sqlite/catalog.rs`: Aligns `CatalogStore` query execution to query `shows` directly with zero joins. SQLite reads B-tree directly without temp tables or filesorts.
- `crates/engine/src/sqlite/catalog_mapping.rs`: Maps `poster_status` tri-state: `1` => local disk `/api/v1/images/posters/{id}.jpg`, `0` => live remote TMDB URL fallback, `2` => `None` (triggers clean UI SVG silhouette).
- `crates/engine/src/tmdb/prefetch/batch.rs`: Implements symmetrical error semantics across both metadata and image caching workers. 200 => status 1; 4xx (404 Not Found) => status 2 (terminal, never retried); 5xx / timeout => status 0 (transient, retry with backoff).
- `crates/frontend/src/components/settings/view.rs` and `crates/frontend/src/components/settings/mod.rs`: Binds `detailed_shows` and `cached_images` signals through the `SettingsModal` container to `CatalogStatusCard`, eliminating split-brain polling.

### 2.2 Interface Contracts (RE-29)
- `ShowSyncStatus` Enum:
  - `Pending = 0`: Not yet processed. Candidate for worker queries.
  - `Completed = 1`: Processed successfully. Metadata populated or image saved to disk.
  - `Unavailable = 2`: Terminal client error (HTTP 4xx / 404). Content missing upstream. Never retried.
- `CatalogStore::get_shows_missing_metadata(limit: usize)`:
  - Query: `SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id FROM shows WHERE metadata_status = 0 ORDER BY popularity DESC, rowid ASC LIMIT ?`
  - Latency: < 1ms via composite index `idx_shows_metadata_status(metadata_status, popularity DESC)`.
- `CatalogStore::get_shows_needing_image_cache(limit: usize)`:
  - Query: `SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id FROM shows WHERE poster_status = 0 AND (poster_url LIKE 'https://%' OR poster_url LIKE 'http://%') ORDER BY popularity DESC, rowid ASC LIMIT ?`
  - Latency: < 1ms via composite index `idx_shows_poster_status(poster_status, popularity DESC)`.
- `CatalogStore::update_shows_metadata_batch(updates: &[ShowMetadataUpdate])`:
  - Updates domain fields in `shows` and sets `metadata_status = COALESCE(update.metadata_status, 1)`.
- `CatalogStore::set_posters_status(ids: &[String], status: i64)`:
  - Updates `poster_status = ?` for the batch.

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database Storage: Trait `CatalogStore` | Real impl: `crates/engine/src/sqlite/catalog.rs` | Test double: `MockCatalogStore`
- Image Storage: Trait `ImageCacheStore` | Real impl: `crates/engine/src/cache/image_store.rs` | Test double: `MockImageStore`
- HTTP Client: Trait `CatalogEnricher` / `TmdbPrefetcher` | Real impl: `crates/engine/src/tmdb/prefetch/` | Test double: `MockCatalogEnricher`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Component: `SettingsModal` & `CatalogStatusCard`
  - Parent Mount File: `crates/frontend/src/components/settings/view.rs`
  - Mount Point / Shell: `SettingsModal` view template inside application modal shell.
  - Route / Command: `/settings` route dialog.
  - Call-Chain Trace: `AppShell (App.tsx / main.rs) -> HeaderNav -> SettingsButton -> SettingsModal -> CatalogStatusCard`
  - Event / Trigger: User opens `/settings` or clicks "Sync Now".
  - Visual Mock Reference: Section 2.3 of S0009 and S0004.
- Route: `GET /api/v1/catalog/status`
  - Parent Mount File: `crates/backend/src/routes/catalog.rs`
  - Mount Point / Shell: Axum router in `crates/backend/src/main.rs`.
  - Route / Command: `GET /api/v1/catalog/status`
  - Call-Chain Trace: `Axum Router -> get_catalog_status_handler -> CatalogStore::get_catalog_stats -> SQLite count index scan`

### 2.5 Hyrum's Law Awareness
- Existing clients query `shows.poster_url`. When `poster_status = 1`, `map_show_tuple` replaces remote URLs with `/api/v1/images/posters/{id}.jpg`. When `poster_status = 2`, `map_show_tuple` yields `None`, allowing frontend consumers to cleanly display SVG silhouettes without broken image 404s. `poster_url` on `shows` retains its original upstream TMDB URL forever.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace dependencies (`sqlx`, `reqwest`, `leptos`, `serde`). No new external crates required.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Terminal 404 Metadata: GIVEN a show in `shows` with `metadata_status = 0` WHEN TMDB returns HTTP 404 Not Found THEN the worker updates `metadata_status = 2` and never queries TMDB for that show again.
- Terminal 404 Image Cache: GIVEN a show with `poster_status = 0` and a remote poster URL WHEN TMDB image CDN returns HTTP 404 Not Found THEN the worker updates `poster_status = 2` and leaves `shows.poster_url` intact without crashing.
- Transient 5xx Retry: GIVEN a show in `shows` with `metadata_status = 0` WHEN TMDB returns HTTP 500 Internal Server Error THEN the worker leaves `metadata_status = 0` and applies exponential backoff cooldown before processing remaining batches.
- Sub-1ms Pacing: GIVEN 230,000 shows in `shows` WHEN `get_shows_missing_metadata(200)` is executed THEN the query completes in under 1ms via the index `idx_shows_metadata_status`.
- Stable UI Signal Propagation: GIVEN the user navigates into Settings Modal WHEN background polling ticks execute THEN `detailed_shows` and `cached_images` remain stable and never reset to 0.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Infinite Loops): For any show where TMDB returns a terminal client error (HTTP 4xx), `metadata_status` or `poster_status` MUST be set to `2`, guaranteeing it is excluded from `WHERE status = 0` queries.
- P-2 (Domain Field Immutability): The poster caching worker SHALL NEVER mutate `shows.poster_url` to NULL. `shows.poster_url` is exclusively authored by the metadata ingestion pipeline.
- P-3 (Zero Filesort Overhead): Queries selecting pending metadata or posters MUST utilize composite covering indexes on `(status, popularity DESC)` without generating SQLite temporary filesort B-trees.

## 4. SUCCESS CRITERIA
- Migration `0012_shows_status_pacing.sql` applies cleanly and passes all test suites.
- Sub-1ms execution on `get_shows_missing_metadata` and `get_shows_needing_image_cache`.
- Both metadata and image caching workers drain queues cleanly to completion with zero infinite loops.
- `SettingsModal` renders stable catalog counts without oscillating or resetting to 0.
