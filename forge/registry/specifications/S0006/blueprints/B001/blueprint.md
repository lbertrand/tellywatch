# B001: Modern Show Detail Page & Media Hub

## 1. OBJECTIVE
- INTENT: Provide a comprehensive Show Detail page (`/shows/:id`) that centralizes rich series metadata, UK streaming deep links, BBFC maturity certification, embedded trailer playback, season/episode watch accordions, and upcoming `next_episode_to_air` scheduling, running 100% locally from SQLite, satisfying Specification S0006.
- GOAL: Centralize all rich metadata onto a dedicated detail hub with sub-10ms local SQLite retrieval, decoupled background batch TMDB rich hydration (`append_to_response`), upcoming episode premiere awareness (`next_episode_to_air`), zero-telemetry YouTube trailer playback, and zero network calls on user navigation.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0006 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28) and strict local-first data isolation:
- Pure Core (`crates/engine/src/pure/bbfc.rs`): Sanitizes and maps international content ratings to official BBFC classifications (`U`, `PG`, `12`, `15`, `18`).
- SQLite Store (`crates/engine/src/sqlite/details.rs`): Manages `show_details`, `show_videos`, and `show_providers` tables, storing backdrop URLs, BBFC rating, YouTube trailer key, JustWatch UK streaming links, and upcoming schedule columns (`next_episode_air_date`, `next_episode_season`, `next_episode_number`, `next_episode_name`), guaranteeing sub-10ms local reads.
- Rich Media Hydrator (`crates/engine/src/tmdb/details.rs`): Decoupled background batch worker that executes single-request TMDB hydration via `GET /3/tv/{id}?append_to_response=content_ratings,videos,watch/providers` and commits rich metadata to SQLite. Never runs on the interactive user navigation path.
- REST Routing (`crates/backend/src/routes/shows.rs`): Serves `GET /api/v1/shows/:id` by reading exclusively from the local SQLite store. Under no circumstances does the endpoint make outbound network calls.
- UI Hero & Media Hub (`crates/frontend/src/pages/show_detail.rs`): Renders full-width backdrop hero, BBFC badge, UK provider launch buttons, upcoming premiere banner (`next_episode_to_air`), privacy-respecting YouTube trailer modal (`youtube-nocookie.com`), and interactive season accordions with instant watch toggles.

### 2.2 Interface Contracts (RE-29)
- `ShowDetailStore` Trait (`crates/engine/src/traits.rs`):
  - `async fn get_show_detail(&self, show_id: &str) -> Result<Option<RichShowDetail>, EngineError>`
  - `async fn upsert_show_detail(&self, detail: &RichShowDetail) -> Result<(), EngineError>`
  - `async fn get_unhydrated_shows(&self, limit: usize) -> Result<Vec<String>, EngineError>`
- `RichShowHydrator` Trait (`crates/engine/src/traits.rs`):
  - `async fn fetch_rich_detail(&self, show_id: &str) -> Result<RichShowDetail, EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct RichShowDetail { pub id: String, pub title: String, pub overview: Option<String>, pub backdrop_url: Option<String>, pub poster_url: Option<String>, pub bbfc_rating: Option<String>, pub trailer: Option<TrailerMetadata>, pub uk_providers: Vec<ProviderDeepLink>, pub seasons: Vec<SeasonDetail>, pub next_episode_to_air: Option<NextEpisodeAirInfo>, pub status: String, pub last_hydrated_at: Option<String> }`
  - `pub struct NextEpisodeAirInfo { pub air_date: String, pub season_number: u32, pub episode_number: u32, pub name: String }`
  - `pub struct TrailerMetadata { pub site: String, pub key: String, pub name: String }`
  - `pub struct ProviderDeepLink { pub provider_id: u32, pub provider_name: String, pub logo_url: Option<String>, pub stream_url: String, pub is_subscription: bool }`
  - `pub struct SeasonDetail { pub season_number: u32, pub name: String, pub episode_count: u32, pub episodes: Vec<EpisodeSummary> }`
  - `pub struct EpisodeSummary { pub episode_number: u32, pub name: String, pub air_date: Option<String>, pub overview: Option<String>, pub is_watched: bool }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `ShowDetailStore` | Real impl: `engine/src/sqlite/details.rs` | Test double: `engine/src/mock_details.rs`
- Network I/O (Background TMDB Worker): Trait: `RichShowHydrator` | Real impl: `engine/src/tmdb/details.rs` | Test double: `engine/src/tmdb/mock_details.rs`
- External OS Dispatch: Trait: `BrowserLauncher` | Real impl: `crates/frontend/src/utils/browser.rs` | Test double: `crates/frontend/tests/mock_browser.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- REST Show Details Endpoint:
  - Parent Mount File: `crates/backend/src/lib.rs` (mounted via `crates/backend/src/routes/shows.rs` and `crates/backend/src/state.rs`)
  - Mount Point / Shell: Axum Router at `/api/v1/shows/:id`
  - Call-Chain Trace: `Axum App Router -> routes::shows::get_show_detail -> ShowDetailStore::get_show_detail -> SQLite (100% local, zero network)`
  - Event / Trigger: Client navigation to `/shows/:id`.
- Show Detail View Route:
  - Parent Mount File: `crates/frontend/src/app.rs` (mounted at dynamic route `#/shows/:id` or `/shows/:id`)
  - Mount Point / Shell: Dynamic Page Route in Frontend Router
  - Call-Chain Trace: `App Shell Router -> ShowDetailPage -> GET /api/v1/shows/:id -> Hero, Accordions, Trailer Modal, Next Episode Banner`
  - Event / Trigger: User clicks any pure poster card anywhere across the app.

### 2.5 Hyrum's Law Awareness
- Missing BBFC ratings default gracefully to "Unrated" without shifting the layout of the hero metadata strip.
- Trailer playback strictly uses `https://www.youtube-nocookie.com/embed/{key}` to prevent third-party tracking cookies.
- When `next_episode_to_air` is absent (e.g. for ended shows), the upcoming premiere banner collapses cleanly without leaving blank space.
- Navigating to `/shows/:id` will never block, fail, or timeout if the internet connection is offline.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `leptos`). No new unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Sub-10ms Local Show Detail Retrieval]: GIVEN a show in SQLite, WHEN user visits `/shows/:id`, THEN local SQLite data SHALL render in under 10ms without any network requests.
- [Zero-Network Offline Integrity]: GIVEN the machine is disconnected from the internet, WHEN user browses any show detail page, THEN the page SHALL render cleanly from SQLite without errors, warnings, or spinners.
- [Single-Request Background Hydration]: GIVEN network connected, WHEN the background hydrator runs, THEN backdrop, BBFC rating, trailer key, UK provider links, and `next_episode_to_air` SHALL all be acquired in a single TMDB HTTP request and committed to SQLite.
- [Next Episode Upcoming Awareness]: GIVEN a returning show with an upcoming episode scheduled, WHEN detail loads from SQLite, THEN `next_episode_to_air` SHALL display the air date and episode number in the detail hero.
- [Zero-Telemetry Trailer Modal]: GIVEN an active trailer, WHEN modal opens, THEN the iframe src SHALL strictly point to `https://www.youtube-nocookie.com/embed/{key}`.
- [UK Provider Deep Link Dispatch]: GIVEN user clicks a streaming provider badge, WHEN dispatched, THEN system browser SHALL launch the exact UK provider streaming URL.

### 3.2 Provable Properties (Invariants)
- P-1 (Offline Render Safety): Navigation to `/shows/:id` SHALL never throw an uncaught panic, trigger an outbound network call, or render a blank screen, regardless of network connectivity or hydration state.
- P-2 (Trailer Privacy Invariant): All embedded trailer iframes SHALL strictly originate from `youtube-nocookie.com`.
- P-3 (Sub-10ms Local Access): Cached show details in SQLite SHALL return in < 10 milliseconds.

## 4. SUCCESS CRITERIA
- Show Detail page renders cinematic hero, official BBFC badge, UK provider links, next episode upcoming banner, and trailer modal.
- All detail page views read 100% locally from SQLite with zero network calls on navigation.
- Cached shows operate 100% offline from local SQLite.
- All quality gates pass cleanly.
