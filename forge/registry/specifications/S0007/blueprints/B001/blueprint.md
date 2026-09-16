# B001: Unified Home Dashboard & Deduplicated Upcoming Drops

## 1. OBJECTIVE
- INTENT: Deliver a unified, local-first living Home Dashboard structured around "Up Next", deduplicated "Upcoming Drops", and "Trending in UK", while permanently decommissioning the linear broadcast EPG and static marketing splash page, satisfying Specification S0007.
- GOAL: Provide an immediate, calm, and relevant dashboard the moment the user opens the app, answering what to watch next and what drops soon on their active subscriptions, functioning resiliently offline.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0007 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core (`crates/engine/src/pure/drops.rs`): Enforces strict single-card deduplication for series with multiple upcoming drops across the 14-day window, resolving the earliest upcoming drop date subtitle.
- Upcoming Drops & Delta Sweeper (`crates/engine/src/schedule/aggregator.rs`): Aggregates 14-day lookahead releases from TVMaze GB and TMDB UK Discover (`air_date.gte`/`air_date.lte`), cross-referencing user's `watchlist` to highlight tracked drops. Checks daily TMDB `/3/tv/changes` for returning series.
- Trending in UK Aggregator (`crates/engine/src/tmdb/trending.rs`): Queries `GET /3/discover/tv?watch_region=GB&with_watch_providers=...` filtered to user-enabled UK providers, caching 24h in SQLite.
- REST Routing (`crates/backend/src/routes/dashboard.rs`): Provides `GET /api/v1/dashboard`, combining Up Next, upcoming drops, and trending discovery into a single atomic JSON payload.
- Living Home View (`crates/frontend/src/pages/home.rs`): Renders three horizontal scroll rows of `PureShowCard` components, with graceful collapse of "Up Next" for new users with zero tracked titles.
- EPG Decommissioning: Completely removes `ScheduleView` linear grid and `MainContainer` splash hero from frontend routing and shell.

### 2.2 Interface Contracts (RE-29)
- `DashboardAggregator` Trait (`crates/engine/src/traits.rs`):
  - `async fn get_dashboard(&self, force_refresh: bool) -> Result<DashboardData, EngineError>`
  - `async fn get_upcoming_drops(&self, days_ahead: u32) -> Result<Vec<UpcomingDropCard>, EngineError>`
  - `async fn get_trending(&self) -> Result<Vec<TrendingShowCard>, EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct DashboardData { pub up_next: Vec<WatchlistEntry>, pub upcoming_drops: Vec<UpcomingDropCard>, pub trending_in_uk: Vec<TrendingShowCard> }`
  - `pub struct UpcomingDropCard { pub show_id: String, pub title: String, pub poster_url: Option<String>, pub earliest_air_date: String, pub drop_subtitle: String, pub provider_name: Option<String> }`
  - `pub struct TrendingShowCard { pub show_id: String, pub title: String, pub poster_url: Option<String>, pub release_year: Option<u32>, pub overview: Option<String> }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `DashboardStore` | Real impl: `engine/src/sqlite/dashboard.rs` | Test double: `engine/src/mock_dashboard.rs`
- Schedule I/O: Trait: `ScheduleClient` | Real impl: `engine/src/schedule/client.rs` | Test double: `engine/src/schedule/mock_schedule.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- REST Dashboard Endpoint:
  - Parent Mount File: `crates/backend/src/lib.rs` (mounted at `/api/v1/dashboard` via `crates/backend/src/routes/dashboard.rs` and `crates/backend/src/state.rs`)
  - Mount Point / Shell: Axum Router
  - Call-Chain Trace: `Axum App Router -> routes::dashboard::get_dashboard -> DashboardAggregator -> SQLite / Remote Feeds`
  - Event / Trigger: Client app boot or clicking header `[Home]` tab.
- Home Dashboard View:
  - Parent Mount File: `crates/frontend/src/app.rs` (mounted as default route `/` and `#/home`)
  - Mount Point / Shell: Main Content Shell
  - Call-Chain Trace: `App Shell Router -> HomeView -> GET /api/v1/dashboard -> 3 Horizontal Scroll Rows`
  - Event / Trigger: App cold boot or header `[Home]` navigation.

### 2.5 Hyrum's Law Awareness
- Horizontal scroll rows support keyboard arrow navigation and mouse-drag scrolling without layout shifts.
- If the user has zero tracked shows, the "Up Next" row collapses cleanly, elevating "Upcoming Drops" and "Trending in UK".

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `leptos`). No new unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Strict Drop Deduplication]: GIVEN a series with 4 episodes airing over the next 14 days, WHEN upcoming drops are evaluated, THEN exactly 1 card for that series SHALL appear showing the earliest drop date.
- [Linear EPG Decommissioning]: GIVEN the application shell, WHEN inspecting routing and components, THEN the old `ScheduleView` linear EPG grid and marketing splash hero SHALL be completely removed.
- [Zero-Tracked Shows Graceful Collapse]: GIVEN a brand new user with 0 tracked shows, WHEN Home loads, THEN "Up Next" row SHALL collapse cleanly and "Upcoming Drops" and "Trending in UK" be displayed prominently.
- [Offline Dashboard Continuity]: GIVEN network disconnected, WHEN Home Dashboard mounts, THEN all 3 rows SHALL populate from local SQLite storage without errors.
- [Watchlist Drop Cross-Referencing]: GIVEN a show on the user's Watchlist with an announced season drop, WHEN upcoming drops evaluate, THEN it SHALL be prioritized and clearly indicated.

### 3.2 Provable Properties (Invariants)
- P-1 (Upcoming Drops Uniqueness): The list of series in Upcoming Drops SHALL contain zero duplicate show IDs.
- P-2 (Subscription Filtering Invariant): All items in Upcoming Drops and Trending SHALL match at least one user-enabled UK provider.
- P-3 (Offline Continuity): The Home Dashboard SHALL render from local SQLite when disconnected from the internet without crashing or blank screens.

## 4. SUCCESS CRITERIA
- Home dashboard renders Up Next, Upcoming Drops (deduplicated), and Trending rows cleanly.
- Old Schedule tab and marketing splash screen are completely eradicated.
- Dashboard renders locally and offline from SQLite.
- All quality gates pass cleanly.
