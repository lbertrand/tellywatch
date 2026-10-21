# B003: Core UX Realignment, Detail Media Hub Completeness & Worker Pipeline Healing

## 1. OBJECTIVE
- INTENT: Satisfy Specification S0006 by healing background worker pipelines, eliminating SQLite query latency, realigning header and settings UX to lean principles, and completing the Show Detail Media Hub and Watchlist closed loops.
- GOAL: Eliminate slow queries with partial indexing, dynamically propagate the TMDB API key to eliminate HTTP 401s, wire Lane 2 to execute unified 1-call hydration advancing metadata and episodes to 100%, replace header cockpit clutter with a single ambient status dot and hover card, simplify settings to a lean sync trigger, enable active watchlist removal on untick, provide bulk season watch actions, mount a 2:3 poster card in the show detail hero, and verify complete end-to-end user journeys.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes the requirements into 5 atomic vertical slices respecting single responsibility (<500 lines per file per RE-28):
- T01: SQLite Partial Index & Query Optimization (`crates/engine/migrations/0018_query_optimizations.sql`, `crates/engine/src/sqlite/catalog.rs`): Adds a partial index on `shows(priority DESC, popularity DESC) WHERE needs_update = 1`, and optimizes `get_catalog_stats()` count subqueries to eliminate slow query warnings during 5s polls.
- T02: Dynamic TMDB API Key & Lane 2 Unified Hydration Pipeline (`crates/engine/src/tmdb/client.rs`, `crates/backend/src/main.rs`, `crates/backend/src/worker/lanes.rs`): Connects `TmdbClient` to `ConfigStore` to resolve API keys dynamically (eliminating HTTP 401s), and wires Lane 2's background sweep to execute `RichShowHydrator` (unified 1-call) so metadata and episodes advance together toward 100%.
- T03: Single Ambient Header Dot & Simplified Settings Modal (`crates/frontend/src/components/header/status.rs`, `crates/frontend/src/components/header/tri_dot.rs`, `crates/frontend/src/components/settings/catalog_status.rs`): Replaces 3 dots and permanently mounted header text with a single ambient status dot (connected, syncing, or degraded/offline) and an accessible hover card showing dual pipelines (Catalog Data & Poster Cache). Prunes the 6-item metrics box in Settings to keep only a clean status line and "Re-sync Catalog" button.
- T04: Compact Watchlist Header, Active Untick Removal & Bulk Season Watch Actions (`crates/frontend/src/components/watchlist.rs`, `crates/frontend/src/components/mod.rs`, `crates/frontend/src/pages/show_detail/seasons.rs`): Replaces the oversized watchlist hero banner with a minimal header, wires `on_watchlist_toggle` to call `DELETE /api/v1/watchlist/{id}` with immediate reactive list filtering, and adds "Mark Season Watched" buttons on each season accordion header and "Mark All Watched" on the hero.
- T05: Show Detail 2:3 Poster Card Column, Watchlist Button Sync & Capstone Verification (`crates/frontend/src/pages/show_detail/hero.rs`, `crates/frontend/src/pages/show_detail.rs`, `crates/frontend/style/main.css`, `tests/e2e/interactive/user_journey.spec.ts`): Adds the 2:3 aspect ratio poster column to `HeroBanner`, resolves button CSS conflicts, synchronizes real `in_watchlist` state on page mount, and verifies the complete user journey via Playwright E2E.

### 2.2 Interface Contracts (RE-29)
- `ConfigStore` Integration on `TmdbClient` (`crates/engine/src/tmdb/client.rs`):
  - `pub fn with_config_store(mut self, config_store: Arc<dyn ConfigStore>) -> Self`
  - `pub async fn resolve_api_key(&self) -> Option<String>`
- Bulk Season Watch API Endpoint (`crates/backend/src/routes/shows.rs`):
  - `POST /api/v1/watch/season` with `{ "show_id": String, "season_number": u32, "watched": bool }` -> `Result<Json<ShowProgress>, StatusCode>`
- Watchlist Removal API Endpoint (`crates/backend/src/routes/watchlist.rs`):
  - `DELETE /api/v1/watchlist/{id}` -> `Result<StatusCode, StatusCode>`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `ShowDetailStore`, `CatalogStore` | Real impl: `crates/engine/src/sqlite/` | Test double: `crates/engine/src/mock/`
- TMDB HTTP I/O: Trait: `RichShowHydrator` | Real impl: `crates/engine/src/tmdb/details.rs` | Test double: `crates/engine/src/tmdb/mock_details.rs`
- Config I/O: Trait: `ConfigStore` | Real impl: `crates/engine/src/config.rs` | Test double: `crates/engine/src/mock_config.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Header Ambient Status Indicator:
  - Parent Mount File: `crates/frontend/src/components/header.rs` (mounted in `crates/frontend/src/app.rs`)
  - Mount Point / Shell: Header navigation bar
  - Route / Command: Global UI Shell
  - Call-Chain Trace: `App Shell (app.rs) -> Header (header.rs) -> HeaderStatusIndicator -> SingleAmbientDot with Hover Telemetry Card`
  - Event / Trigger: Status poll every 5s or user hover/focus.
- Watchlist View:
  - Parent Mount File: `crates/frontend/src/components/mod.rs` (mounted at `#watchlist`)
  - Mount Point / Shell: App Main Container
  - Route / Command: `#/watchlist`
  - Call-Chain Trace: `App Shell (app.rs) -> WatchlistView -> WatchlistCardItem -> handle_watchlist_toggle -> DELETE /api/v1/watchlist/{id}`
  - Event / Trigger: User navigates to Watchlist or clicks bookmark toggle button.
- Show Detail View:
  - Parent Mount File: `crates/frontend/src/app.rs`
  - Mount Point / Shell: Dynamic page route `#/shows/:id`
  - Route / Command: `#/shows/:id`
  - Call-Chain Trace: `App Shell (app.rs) -> ShowDetailPage (show_detail.rs) -> HeroBanner (hero.rs) -> 2:3 Poster Card + Watchlist Button + SeasonAccordion (seasons.rs) -> Mark Season Watched`
  - Event / Trigger: User clicks any show card.

### 2.5 Hyrum's Law Awareness
- Partial index on `shows(priority DESC, popularity DESC) WHERE needs_update = 1` specifically targets rows needing updates, guaranteeing zero overhead on general catalog searches.
- Season and series titles from TMDB are displayed exactly as returned without forced mutation.
- Unticking a show in WatchlistView removes the item optimistically from the DOM in <16ms while the asynchronous `DELETE` request completes.

### 2.6 External Dependencies (RE-35)
- Standard workspace dependencies (`sqlx`, `reqwest`, `leptos`, `tokio`). No new external libraries.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Needs Update Query Performance]: GIVEN a catalog with 100,000 shows and 0 rows needing update WHEN `get_shows_needing_update` executes THEN it SHALL return in under 1ms using the partial index.
- [Dynamic TMDB Key Authorization]: GIVEN a TMDB API key saved in config WHEN Lane 1 or Lane 2 calls TMDB THEN requests SHALL include the key and return 200 OK without 401 Unauthorized errors.
- [Lane 2 Unified Hydration]: GIVEN unhydrated shows in the catalog WHEN Lane 2 executes its background sweep THEN it SHALL hydrate metadata, backdrop, streaming links, and seasons/episodes in one call per show.
- [Header Ambient Status Hover]: GIVEN the application header WHEN rendered THEN a single status dot SHALL indicate ambient health without permanent label text and hovering SHALL reveal dual pipeline telemetry.
- [Settings Modal Clean Sync]: GIVEN the Settings modal WHEN opened THEN it SHALL display a clean status line and Re-sync Catalog button without the 6-metric numbers grid.
- [Watchlist Active Untick Removal]: GIVEN a show in the user's watchlist WHEN the user unticks the card THEN it SHALL immediately vanish from the visible grid and be deleted from SQLite.
- [Show Detail 2:3 Poster Display]: GIVEN any show on `/shows/:id` WHEN rendered THEN the hero SHALL display a 2:3 aspect ratio poster card alongside the title and synopsis.
- [Bulk Season Mark Watched]: GIVEN a season accordion on the show detail page WHEN the user clicks Mark Season Watched THEN all episodes in that season SHALL transition to watched.

### 3.2 Provable Properties (Invariants)
- P-1 (Sub-10ms Query Bounds): All catalog and delta polling queries MUST complete in under 10 milliseconds.
- P-2 (Closed-Loop Watchlist Invariant): Unticking a watchlist item in the UI MUST dispatch `DELETE /api/v1/watchlist/{id}` and permanently remove it from the database.
- P-3 (Zero Header Label Noise): No permanent metric text strings SHALL be visible on the header bar outside of the hover card.

## 4. SUCCESS CRITERIA
- 0 slow query warnings in `cargo run` output.
- 0 HTTP 401 Unauthorized errors from worker lanes.
- Episodes and metadata progress together in background.
- Single ambient header dot with 2-pipeline hover card.
- Settings page pruned of 6-metric numbers grid.
- Watchlist untick actively deletes from backend and UI.
- Detail page displays 2:3 poster card and functional watchlist/bulk watch buttons.
- All unit, integration, and Playwright E2E tests pass cleanly.
