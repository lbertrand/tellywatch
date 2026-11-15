# B001: Next-Gen UI/UX, UK Air Date Integrity, Watchlist Search & Rich Media Hub

## 1. OBJECTIVE
- INTENT: Architect a cohesive, modern visual experience across Home, Watchlist, and Show Detail, while establishing regional air date integrity, dual-title local FTS5 search indexing, direct TMDB CDN episode still rendering, automated trending provider resolution, and a unified `tmdb_jobs` priority queue worker pool that preserves local-first performance.
- GOAL: Deliver responsive season tabs with 16:9 episode cards, sub-5ms reactive watchlist title search, an unboxed Home dashboard featuring a "New Series Premieres" row, a fully populated "Trending in UK" carousel matching user subscriptions, on-card 3-dot contextual action menus, 16:9 episode stills resolved directly to TMDB CDN URLs, sub-10ms dual-title search, and zero dead routes.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The architecture is structured across four decoupled crates following the Pure Core / Effectful Shell boundary:
- `crates/shared`: Extended domain DTO models:
  - `ShowSearchResult`: `original_title: Option<String>`.
  - `RichShowDetail`: `origin_country: Option<String>`, `original_network: Option<String>`, `original_title: Option<String>`.
  - `EpisodeDetail` and `EpisodeRecord`: `still_path: Option<String>`, `runtime: Option<u32>`.
  - `SeasonDetail` and `SeasonSummary`: `poster_url: Option<String>`, `overview: Option<String>`.
  - `DashboardData`: `premieres: Vec<UpcomingDropCard>`.
- `crates/engine`:
  - `sqlite/migrations/0021`–`0036`: Adds `original_title`, `origin_country`, `original_network` to `shows`/`show_details`; rebuilds `shows_fts` with `(title, original_title, overview)`; consolidates background show and season hydration into the persistent `tmdb_jobs` priority queue (`QueueStore`) and drops legacy status columns and image cache tables.
  - `tmdb/trending.rs`: Extends `TrendingProvider::refresh_trending_cache` to resolve UK watch providers for trending titles lacking provider data, preventing empty filter drops.
  - `pure/regional_air_date.rs`: Side-effect-free evaluator classifying domestic UK vs foreign origin releases.
  - `sqlite/details.rs`, `sqlite/catalog.rs`, & `sqlite/queue.rs`: Persistence, FTS5 search indexing both `title` and `original_title`, and `tmdb_jobs` priority queue management.
  - `tmdb/details.rs`: Extended parser capturing localized English `name`, `original_name`, episode stills, runtimes, and origin metadata during hydration.
- `crates/backend`:
  - `routes/dashboard.rs`: Exposes `premieres` and fully populated `trending_shows` in `GET /api/v1/dashboard`.
  - `worker/pool.rs` & `worker/daily_sync.rs`: Unified 16-worker TMDB hydration pool and daily sync pipeline (`Watch Providers` -> `Daily Export Seeder` -> `Delta Sweeper` & `Trending Refresh`) without synchronous UI blocking.
- `crates/frontend`:
  - `pages/home.rs`: Unboxed layout removing `.dashboard-hero`, adding page header, `New Series Premieres` row, and populated `Trending in UK` row.
  - `components/watchlist.rs`: Instant reactive search input, filter pills, multi-sort dropdown, and on-card 3-dot action menu eliminating text buttons under cards.
  - `pages/show_detail/seasons.rs`: Horizontal Season Tabs and 16:9 responsive episode card grid resolving `still_path` to TMDB CDN URLs.
  - `pages/show_detail/hero.rs`: Foreign air date badge and disclaimer rendering.
  - `components/router.rs` & `components/mod.rs`: Removal of legacy `MainContainer` and normalization of `#discover` to `#home`.

### 2.2 Interface Contracts (RE-29)
```rust
// crates/shared/src/models/details.rs
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RichShowDetail {
    pub original_title: Option<String>,
    pub origin_country: Option<String>,
    pub original_network: Option<String>,
}

// crates/shared/src/models/watchlist.rs
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpisodeDetail {
    pub season_number: u32,
    pub episode_number: u32,
    pub name: String,
    pub air_date: Option<String>,
    pub overview: Option<String>,
    pub watched: bool,
    pub still_path: Option<String>,
    pub runtime: Option<u32>,
}
```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Job Queue Storage: Trait: `QueueStore` | Real impl: `crates/engine/src/sqlite/queue.rs` | Test double: `crates/engine/src/mock/mod.rs (MockEngine)`
- Trending Provider: Trait: `TrendingProvider` | Real impl: `crates/engine/src/tmdb/trending.rs` | Test double: `crates/engine/tests/trending_provider_tests.rs`
- Database Storage: Trait: `DashboardStore` | Real impl: `crates/engine/src/sqlite/dashboard.rs` | Test double: `crates/engine/src/mock/mod.rs (MockDashboardStore)`
- Catalog FTS5 Storage: Trait: `CatalogStore` | Real impl: `crates/engine/src/sqlite/catalog.rs` | Test double: `crates/engine/src/mock/mod.rs (MockCatalogStore)`
- Show Detail Storage: Trait: `ShowDetailStore` | Real impl: `crates/engine/src/sqlite/details.rs` | Test double: `crates/engine/src/mock/mod.rs (MockShowDetailStore)`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Trending Provider Ingestion & Mounting:**
  - Parent Mount File: `crates/engine/src/tmdb/trending.rs`
  - Mount Point / Shell: Daily Sync Pipeline (`backend/src/worker/daily_sync.rs`)
  - Route / Command: `GET /api/v1/dashboard`
  - Call-Chain Trace: `DailySyncService -> refresh_trending_cache -> resolve UK watch providers -> SQLite trending_shows -> GET /api/v1/dashboard -> HomeView ("Trending in UK")`
- **Home Dashboard Premieres Row & Unboxed Header:**
  - Parent Mount File: `crates/frontend/src/pages/home.rs`
  - Mount Point / Shell: `HomeView`
  - Route / Command: `#/home` or `/`
  - Call-Chain Trace: `App (app.rs) -> render_app_tab_content_with_nav (components/mod.rs) -> HomeView (pages/home.rs) -> HorizontalRow ("New Series Premieres" & "Trending in UK")`
- **Show Detail Season Tabs & 16:9 Episode Card Grid:**
  - Parent Mount File: `crates/frontend/src/pages/show_detail.rs`
  - Mount Point / Shell: `ShowDetailPage`
  - Route / Command: `#/show/:id`
  - Call-Chain Trace: `App (app.rs) -> render_app_tab_content_with_nav (components/mod.rs) -> ShowDetailPage (pages/show_detail.rs) -> SeasonTabsSelector -> EpisodeCardGrid -> TMDB CDN Still URL`
- **Watchlist Real-Time Search, Filter Bar & On-Card 3-Dot Action Menu:**
  - Parent Mount File: `crates/frontend/src/components/watchlist.rs`
  - Mount Point / Shell: `WatchlistView`
  - Route / Command: `#/watchlist`
  - Call-Chain Trace: `App (app.rs) -> render_app_tab_content_with_nav (components/mod.rs) -> WatchlistView (components/watchlist.rs) -> WatchlistSearchFilterBar -> WatchlistGrid -> WatchlistCardMenu`
- **Decommissioning Legacy Discovery & Fixing Back Navigation:**
  - Parent Mount Files: `crates/frontend/src/components/router.rs`, `crates/frontend/src/components/mod.rs`, and `crates/frontend/src/pages/show_detail.rs`
  - Mount Point / Shell: App Router & Detail Nav Bar
  - Route / Command: `#/home` replaces `#/discover`; detail back button updates from `#discover` to `#home`.

### 2.5 Hyrum's Law Awareness
- Existing clients expecting `EpisodeDetail` without `still_path` or `runtime` will deserialize safely because serde defaults to `None`.
- Rebuilding `shows_fts` preserves existing rowids and does not invalidate existing watchlist or detail associations.

### 2.6 External Dependencies (RE-35)
- No new third-party dependencies required. Utilizes existing `leptos 0.8`, `sqlx 0.9`, `serde`, and `tokio`.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Trending watch provider resolution: GIVEN a weekly trending show without local provider data WHEN refresh_trending_cache executes THEN the system queries TMDB UK watch providers, associates them with the show, and includes it in trending_shows if matching user subscriptions.
- Episode still image URL resolution: GIVEN an episode with a relative `still_path` WHEN rendered in `EpisodeCardGrid` THEN it resolves to the TMDB `w300` CDN URL.
- Foreign show date disambiguation: GIVEN a show with origin country CA and no UK schedule entries WHEN `evaluate_regional_air_date` is called THEN it returns `ForeignOriginOnly` with origin country and original network.
- Dual-title search query matching: GIVEN a show stored with title "Money Heist" and original_title "La Casa de Papel" WHEN user searches either string in local FTS5 THEN it returns the show in under 10 milliseconds without making network calls.
- Watchlist 3-dot menu trigger: GIVEN a card on the watchlist grid WHEN user clicks the 3-dot icon THEN the floating menu opens presenting "Mark Season Watched" and "Reset Progress" without triggering card navigation.

### 3.2 Provable Properties (Invariants)
- P-1 (UK Drops Cleanliness): No episode with `ForeignOriginOnly` status shall ever be returned in `get_upcoming_drops`.
- P-2 (Local Search Bounds): All catalog searches and watchlist filtering shall execute strictly against local SQLite without synchronous external HTTP calls.
- P-3 (Orphan Route Absence): Navigating through any link or button in the application SHALL NOT trigger or mount `#discover` or `MainContainer`.
- P-4 (Direct CDN Artwork Delivery): Episode stills, posters, and backdrops shall resolve directly to TMDB CDN URLs without local disk cache storage.
- P-5 (Trending Population Integrity): Trending in UK shall display all top trending titles whose UK providers match active subscriptions.

## 4. SUCCESS CRITERIA
- 100% test pass rate across `cargo test` and zero Clippy warnings.
- Trending in UK displays a rich carousel of popular shows matching enabled subscriptions rather than a single isolated card.
- Episode thumbnail stills rendered via direct TMDB CDN URLs in 16:9 episode cards.
- Dual-title local search matches both English and original language titles in <10ms.
- Foreign broadcast dates display clear origin country badges with UK TBA notes.
- Watchlist search filters instantaneously and card actions are housed in floating on-card 3-dot menus.
- Show Detail renders responsive season tabs and 16:9 episode cards.
- Legacy `#discover` route and `MainContainer` completely eliminated.
