# B001: Unified Home Dashboard & Deduplicated Upcoming Drops

## 1. OBJECTIVE
- INTENT: Deliver a unified, local-first living Home Dashboard structured around "Up Next", deduplicated "Upcoming Drops", and "Trending in UK", complete continuous ingestion with automated 24h delta sweeping, surface next episode to air hero countdowns, deliver smart reverse-order season accordions with active watch state priority over ended series collapse, and permanently decommission the linear broadcast EPG and static marketing splash page, satisfying Specification S0007.
- GOAL: Provide an immediate, calm, and relevant dashboard the moment the user opens the app, answering what to watch next and what drops soon on their active subscriptions, reading from SQLite in under 10ms and functioning resiliently offline.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0007 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core (`crates/engine/src/pure/drops.rs`): Enforces strict single-card deduplication for series with multiple upcoming drops across the 14-day lookahead window, formatting human-readable earliest drop subtitles (e.g. "Drops Friday", "15 Nov").
- SQLite Dashboard & Drops Store (`crates/engine/src/sqlite/dashboard.rs`): Joins `schedule_items`, `user_subscriptions` (`is_enabled = 1`), and `watchlist` to retrieve upcoming releases within 14 days, prioritizing tracked titles and returning data in <10ms without network access.
- Trending Aggregator & Background Refresh (`crates/engine/src/tmdb/trending.rs`): Reads cached UK trending titles from SQLite for immediate UI rendering, while an asynchronous background refresher synchronizes with TMDB Discover weekly trending.
- REST Routing (`crates/backend/src/routes/dashboard.rs`): Provides `GET /api/v1/dashboard`, assembling Up Next, deduplicated upcoming drops, and trending titles into an atomic `DashboardData` JSON payload.
- Continuous 24h Delta Sweeper (`crates/backend/src/worker/coordinator.rs`): Runs an automated background timer loop querying `TmdbChangesClient::fetch_changed_show_ids` and flagging modified returning series with `needs_update = 1` for Lane 1 priority re-hydration.
- Show Detail Media Hub Polish & Smart Season Accordions (`crates/frontend/src/pages/show_detail/hero.rs` & `crates/frontend/src/pages/show_detail/seasons.rs`): Surfaces native `next_episode_to_air` countdown banner, displays `"✓ Series Completed"` or `"✓ Caught Up"` in hero, renders seasons in reverse numerical order, and applies explicit expansion precedence: active in-progress season (0 < watched < total) is uncollapsed by default even for ended series; otherwise all seasons remain collapsed.
- Pure Card Returning Drop Subtitle (`crates/frontend/src/components/card.rs`): Displays `"S{n} Drops {date}"` on `PureShowCard` when all currently aired episodes of a tracked series are watched.
- Living Home View (`crates/frontend/src/pages/home.rs`): Renders three horizontal scroll carousels of `PureShowCard` components with four-state surface handling (Empty, Loading, Populated, Error). Gracefully collapses "Up Next" for new users with zero tracked titles.
- Decommissioning & Shell Mounting (`crates/frontend/src/app.rs`): Replaces legacy linear `ScheduleView` and static `MainContainer` splash hero with `HomeView` as root route `/` and `#/home`, and sets `[Home]` as primary header tab.

### 2.2 Interface Contracts (RE-29)
- `DashboardStore` Trait (`crates/engine/src/traits.rs`):
  - `async fn get_dashboard_data(&self) -> Result<DashboardData, EngineError>`
  - `async fn get_upcoming_drops(&self, lookahead_days: u32) -> Result<Vec<UpcomingDropCard>, EngineError>`
  - `async fn get_cached_trending(&self) -> Result<Vec<TrendingShowCard>, EngineError>`
  - `async fn update_trending_cache(&self, items: &[TrendingShowCard]) -> Result<(), EngineError>`
- `TrendingProvider` Trait (`crates/engine/src/traits.rs`):
  - `async fn fetch_trending_uk(&self) -> Result<Vec<TrendingShowCard>, EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct DashboardData { pub up_next: Vec<WatchlistEntry>, pub upcoming_drops: Vec<UpcomingDropCard>, pub trending_in_uk: Vec<TrendingShowCard> }`
  - `pub struct UpcomingDropCard { pub show_id: String, pub title: String, pub poster_url: Option<String>, pub earliest_air_date: String, pub drop_subtitle: String, pub provider_name: Option<String>, pub is_watchlist_priority: bool }`
  - `pub struct TrendingShowCard { pub show_id: String, pub title: String, pub poster_url: Option<String>, pub release_year: Option<u32>, pub overview: Option<String>, pub provider_ids: Vec<String> }`
  - `pub enum SeasonWatchStatus { Unwatched, InProgress { watched: usize, total: usize }, CaughtUp { watched: usize, upcoming: usize, next_air_date: Option<String> }, Completed { total: usize } }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `DashboardStore` | Real impl: `crates/engine/src/sqlite/dashboard.rs` | Test double: `MockDashboardStore`
- Trending Remote API: Trait: `TrendingProvider` | Real impl: `crates/engine/src/tmdb/trending.rs` | Test double: `MockTrendingProvider`
- Changes Delta API: Trait: `TmdbChangesProvider` | Real impl: `crates/engine/src/tmdb/changes.rs` | Test double: `MockTmdbChangesProvider`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- REST Dashboard Endpoint:
  - Parent Mount File: `crates/backend/src/lib.rs` (mounted at `/api/v1/dashboard` via `crates/backend/src/routes/dashboard.rs` and `crates/backend/src/routes/mod.rs`)
  - Mount Point / Shell: Axum Router
  - Route / Command: `GET /api/v1/dashboard`
  - Call-Chain Trace: `Axum App Router -> routes::dashboard::get_dashboard_handler -> DashboardStore::get_dashboard_data -> SQLite / Pure Deduplicator -> JSON Response`
  - Event / Trigger: Client app cold boot or clicking header `[Home]` tab.
  - Visual Mock Reference: Section 2.3 of Specification S0007 (ASCII Wireframe with 3 horizontal rows).
- 24h Delta Sweeper Background Loop:
  - Parent Mount File: `crates/backend/src/worker/coordinator.rs`
  - Mount Point / Shell: Background Worker Coordinator Supervisor
  - Route / Command: Periodic tokio interval task (24h)
  - Call-Chain Trace: `WorkerCoordinator::spawn -> run_delta_sweeper -> TmdbChangesClient::fetch_changed_show_ids -> mark_show_stale_for_delta -> Lane 1 Re-hydration`
  - Event / Trigger: Periodic 24h interval timer or initial startup pulse.
- Show Detail Media Hub & Smart Season Accordions:
  - Parent Mount File: `crates/frontend/src/pages/show_detail/hero.rs` and `crates/frontend/src/pages/show_detail/seasons.rs`
  - Mount Point / Shell: ShowDetail Hero Banner & Season Accordion List
  - Call-Chain Trace: `ShowDetailPage -> HeroBanner (next_episode countdown, series caught-up badge) -> SeasonAccordion (reverse numerical order, active in-progress precedence over ended collapse)`
  - Event / Trigger: Mounting show detail view or toggling episode watch state.
- Home Dashboard View:
  - Parent Mount File: `crates/frontend/src/app.rs` (mounted as default root view `/` and `#/home`)
  - Mount Point / Shell: Main Content Shell
  - Route / Command: `/` and `#/home`
  - Call-Chain Trace: `App Shell Router -> render_app_tab_content ("home" / default) -> HomeView -> GET /api/v1/dashboard -> 3 Horizontal Scroll Rows`
  - Event / Trigger: App cold boot or header `[Home]` navigation.
  - Visual Mock Reference: Section 2.3 of Specification S0007 (ASCII Wireframe: Up Next, Upcoming Drops, Trending in UK).

### 2.5 Hyrum's Law Awareness
- Horizontal scroll rows support keyboard arrow navigation and mouse-drag scrolling without layout shifts.
- If the user has zero tracked shows, the "Up Next" row collapses cleanly, elevating "Upcoming Drops" and "Trending in UK".
- Seasons render in reverse numerical order. An active in-progress season currently being watched (0 < watched < total) is always uncollapsed by default, strictly taking precedence over the ended series collapse rule. When no season is actively in progress, ended or completed series have all seasons collapsed by default.
- Navigating to Home reads strictly from SQLite in <10ms; background trending updates and delta sweeps never cause layout thrash or pop-in shifts.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `leptos`, `serde`). Zero new unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Strict Drop Deduplication]: GIVEN a series with 4 episodes airing over the next 14 days WHEN upcoming drops are evaluated THEN exactly 1 card for that series SHALL appear showing the earliest drop date.
- [Linear EPG Decommissioning]: GIVEN the application shell WHEN inspecting routing and components THEN the old `ScheduleView` linear EPG grid and marketing splash hero SHALL be completely removed.
- [Zero-Tracked Shows Graceful Collapse]: GIVEN a brand new user with 0 tracked shows WHEN Home loads THEN "Up Next" row SHALL collapse cleanly and "Upcoming Drops" and "Trending in UK" be displayed prominently.
- [Offline Dashboard Continuity]: GIVEN network disconnected WHEN Home Dashboard mounts THEN all 3 rows SHALL populate from local SQLite storage without errors.
- [Watchlist Drop Cross-Referencing]: GIVEN a show on the user's Watchlist with an announced season drop WHEN upcoming drops evaluate THEN it SHALL be prioritized and clearly indicated.
- [Trending Background Refresh]: GIVEN cached trending in SQLite WHEN background refresh executes THEN SQLite cache SHALL update with latest TMDB trending titles without blocking the UI.
- [Delta Sweeper Ingestion Loop]: GIVEN 24h background timer pulse WHEN changed show IDs are swept from TMDB THEN matching series SHALL be flagged with needs_update = 1 for priority re-hydration.
- [Active Season Overrides Ended Collapse]: GIVEN a series with status "Ended" where the user has watched 4 of 12 episodes in Season 3 WHEN viewing SeasonAccordion THEN Season 3 SHALL be uncollapsed by default and all other seasons collapsed.
- [Ended Series With Zero In-Progress Collapsed]: GIVEN an ended series where all episodes are watched or zero are in progress WHEN viewing SeasonAccordion THEN all seasons SHALL be collapsed by default.

### 3.2 Provable Properties (Invariants)
- P-1 (Upcoming Drops Uniqueness): The list of series in Upcoming Drops SHALL contain zero duplicate show IDs.
- P-2 (Subscription Filtering Invariant): All items in Upcoming Drops and Trending SHALL match at least one user-enabled UK provider.
- P-3 (Zero-Network UI Invariant): Rendering and navigating the Home Dashboard SHALL read exclusively from local SQLite in <10ms without initiating external HTTP requests.
- P-4 (Non-Blocking Background Ingestion): Background delta sweeps and trending refreshes SHALL execute asynchronously without blocking HTTP request handling or UI interactivity.
- P-5 (Active Season Precedence Invariant): Active in-progress season expansion (0 < watched < total) SHALL strictly override the ended series collapse rule.

## 4. SUCCESS CRITERIA
- Home dashboard renders Up Next, Upcoming Drops (deduplicated), and Trending rows cleanly.
- Old Schedule tab and marketing splash screen are completely eradicated.
- Dashboard renders locally and offline from SQLite in under 10ms.
- 24h delta sweeper automatically discovers returning series changes without manual intervention.
- Active in-progress season is always uncollapsed by default, including for ended series.
- Ended series with zero active in-progress seasons have 100% of seasons collapsed by default.
- In-progress seasons correctly distinguish between "Caught Up" and "Completed".
- Background worker refreshes trending cache into SQLite asynchronously.
- All quality gates pass cleanly.
