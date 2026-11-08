# B001: Next-Gen UI/UX, UK Air Date Integrity, Watchlist Search & Rich Media Hub

## 1. OBJECTIVE
- INTENT: Architect a cohesive, modern visual experience across Home, Watchlist, and Show Detail, while establishing regional air date integrity that eliminates false UK broadcast claims, moving card actions to an on-card 3-dot menu, and completely removing legacy orphan routes.
- GOAL: Deliver responsive season tabs with 16:9 episode cards, sub-5ms reactive watchlist title search, an unboxed Home dashboard featuring a "New Series Premieres" row, on-card 3-dot contextual action menus, accurate origin country air date attribution, and zero dead routes.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The architecture is structured across four decoupled crates following the Pure Core / Effectful Shell boundary:
- `crates/shared`: Extended domain DTO models:
  - `RichShowDetail`: `origin_country: Option<String>`, `original_network: Option<String>`.
  - `EpisodeDetail` and `EpisodeRecord`: `still_path: Option<String>`, `runtime: Option<u32>`.
  - `SeasonDetail` and `SeasonSummary`: `poster_url: Option<String>`, `overview: Option<String>`.
  - `DashboardData`: `premieres: Vec<UpcomingDropCard>`.
- `crates/engine`:
  - `sqlite/migrations/0021_rich_media_and_regional_metadata.sql`: Additive columns for shows, show_details, seasons, and episodes.
  - `pure/regional_air_date.rs`: Side-effect-free evaluator classifying domestic UK vs foreign origin releases.
  - `sqlite/details.rs` & `sqlite/dashboard.rs`: Persistence and query methods for rich metadata and upcoming premieres.
  - `tmdb/details.rs`: Extended parser capturing episode stills, runtimes, and origin metadata during 1-call hydration.
- `crates/backend`:
  - `routes/dashboard.rs`: Exposes `premieres` in `GET /api/v1/dashboard`.
- `crates/frontend`:
  - `pages/home.rs`: Unboxed layout removing `.dashboard-hero`, adding page header and `New Series Premieres` row.
  - `components/watchlist.rs`: Instant reactive search input, filter pills, multi-sort dropdown, and on-card 3-dot action menu eliminating text buttons under cards.
  - `pages/show_detail/seasons.rs`: Horizontal Season Tabs and 16:9 responsive episode card grid.
  - `pages/show_detail/hero.rs`: Foreign air date badge and disclaimer rendering.
  - `components/router.rs` & `components/mod.rs`: Removal of legacy `MainContainer` and normalization of `#discover` to `#home`.

### 2.2 Interface Contracts (RE-29)
```rust
// crates/shared/src/models/details.rs
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RichShowDetail {
    // ... existing fields ...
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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeasonDetail {
    pub season_number: u32,
    pub episode_count: u32,
    pub name: String,
    pub episodes: Vec<EpisodeDetail>,
    pub poster_url: Option<String>,
    pub overview: Option<String>,
}

// crates/engine/src/pure/regional_air_date.rs
pub enum RegionalAirDateStatus {
    ConfirmedUk { air_date: String, channel_or_service: String },
    ForeignOriginOnly { origin_country: String, original_network: Option<String>, foreign_date: String },
    Unknown,
}

pub fn evaluate_regional_air_date(
    origin_country: Option<&str>,
    original_network: Option<&str>,
    tmdb_air_date: Option<&str>,
    verified_uk_schedule_date: Option<(&str, &str)>, // (air_date, channel)
) -> RegionalAirDateStatus;
```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database Storage: Trait: `DashboardStore` | Real impl: `crates/engine/src/sqlite/dashboard.rs` | Test double: `crates/engine/src/mock/mod.rs (MockDashboardStore)`
- Show Detail Storage: Trait: `ShowDetailStore` | Real impl: `crates/engine/src/sqlite/details.rs` | Test double: `crates/engine/src/mock/mod.rs (MockShowDetailStore)`
- External TMDB Hydration: Trait: `ExternalShowHydrator` | Real impl: `crates/engine/src/tmdb/details.rs` | Test double: `crates/engine/src/mock/mod.rs (MockShowHydrator)`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Home Dashboard Premieres Row & Unboxed Header:**
  - Parent Mount File: `crates/frontend/src/pages/home.rs`
  - Mount Point / Shell: `HomeView`
  - Route / Command: `#/home` or `/`
  - Call-Chain Trace: `App (app.rs) -> render_app_tab_content_with_nav (components/mod.rs) -> HomeView (pages/home.rs) -> HorizontalRow ("New Series Premieres")`
  - Event / Trigger: Dashboard data load on initial page mount.
  - Visual Mock Reference: Section 2.3 wireframe mock in `S0011/specification.md`.
- **Watchlist Real-Time Search, Filter Bar & On-Card 3-Dot Action Menu:**
  - Parent Mount File: `crates/frontend/src/components/watchlist.rs`
  - Mount Point / Shell: `WatchlistView`
  - Route / Command: `#/watchlist`
  - Call-Chain Trace: `App (app.rs) -> render_app_tab_content_with_nav (components/mod.rs) -> WatchlistView (components/watchlist.rs) -> WatchlistSearchFilterBar -> WatchlistGrid -> WatchlistCardMenu`
  - Event / Trigger: User types into search input, clicks filter pills (`All`, `In Progress`, `Airing Soon`, `Completed`), or clicks the 3-dot icon on a card to open the floating actions menu.
- **Show Detail Season Tabs & 16:9 Episode Card Grid:**
  - Parent Mount File: `crates/frontend/src/pages/show_detail.rs`
  - Mount Point / Shell: `ShowDetailPage`
  - Route / Command: `#/show/:id`
  - Call-Chain Trace: `App (app.rs) -> render_app_tab_content_with_nav (components/mod.rs) -> ShowDetailPage (pages/show_detail.rs) -> SeasonTabsSelector -> EpisodeCardGrid`
  - Event / Trigger: Route hash matching `show/:id` and user selecting season tab pill.
- **Decommissioning Legacy Discovery & Fixing Back Navigation:**
  - Parent Mount Files: `crates/frontend/src/components/router.rs`, `crates/frontend/src/components/mod.rs`, and `crates/frontend/src/pages/show_detail.rs`
  - Mount Point / Shell: App Router & Detail Nav Bar
  - Route / Command: `#/home` replaces `#/discover`; detail back button updates from `#discover` to `#home`.
  - Call-Chain Trace: User clicks "<- Back to Home" in `ShowDetailPage` -> browser updates hash to `#/home` -> router mounts `HomeView`.

### 2.5 Hyrum's Law Awareness
- Existing clients expecting `EpisodeDetail` without `still_path` or `runtime` will deserialize safely because serde defaults to `None`.
- Tests relying on the exact class name `.dashboard-hero` on `HomeView` will be updated to target `.home-view` and the new semantic header.
- The router mapping for unrecognized hashes will now redirect cleanly to `home` instead of mounting legacy `MainContainer`.
- Tests targeting `.watchlist-card-actions` will be updated to target the on-card 3-dot trigger and popover menu items.

### 2.6 External Dependencies (RE-35)
- No new third-party dependencies required. Utilizes existing `leptos 0.8`, `sqlx 0.9`, `serde`, and `tokio`.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Foreign show date disambiguation: GIVEN a show with origin country CA and no UK schedule entries WHEN `evaluate_regional_air_date` is called THEN it returns `ForeignOriginOnly` with origin country and original network.
- UK domestic show air date: GIVEN a show with origin country GB and a TMDB air date WHEN `evaluate_regional_air_date` is called THEN it returns `ConfirmedUk` with the date.
- Watchlist in-memory filtering: GIVEN a watchlist containing 20 shows WHEN user types "slow" into the search bar THEN the grid renders only shows containing "slow" in under 5 milliseconds.
- Watchlist 3-dot menu trigger: GIVEN a card on the watchlist grid WHEN user clicks the 3-dot icon THEN the floating menu opens presenting "Mark Season Watched" and "Reset Progress" without triggering card navigation.
- Season tab switching: GIVEN a series with 5 seasons WHEN user clicks Season 3 tab THEN the active season signal updates and renders only Season 3 episode cards.
- Legacy discover hash normalization: GIVEN a browser navigation directly to `#/discover` WHEN `parse_tab_from_hash` is executed THEN it returns "home".

### 3.2 Provable Properties (Invariants)
- P-1 (UK Drops Cleanliness): No episode with `ForeignOriginOnly` status shall ever be returned in `get_upcoming_drops`.
- P-2 (Zero Network Search): Watchlist title search and filter tab switching shall execute entirely in client WASM memory without issuing HTTP fetch requests.
- P-3 (Unbroken Navigation Trace): Every back link on the Show Detail page shall route exclusively to `#home`.

## 4. SUCCESS CRITERIA
- 100% test pass rate across `cargo test` and zero Clippy warnings.
- Foreign broadcast dates display clear origin country badges with UK TBA notes.
- Watchlist search filters instantaneously and card actions are housed in floating on-card 3-dot menus.
- Show Detail renders responsive season tabs and 16:9 episode cards.
- Legacy `#discover` route and `MainContainer` completely eliminated.
