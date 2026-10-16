# B001: Modern Show Detail Page & Media Hub

## 1. OBJECTIVE
- INTENT: Provide a comprehensive Show Detail page (`/shows/:id`) that centralizes rich series metadata, interactive "Add to Watchlist" toggling, UK streaming deep links, BBFC maturity certification, embedded trailer playback, season/episode watch accordions, and upcoming `next_episode_to_air` scheduling, running local-first from SQLite with a unified 1-call hydration engine and priority queue, satisfying Specification S0006.
- GOAL: Centralize all rich metadata onto a dedicated detail hub with sub-10ms local SQLite retrieval, unified single-call background batch TMDB rich hydration (`append_to_response`), instant priority lane preemption for user navigation and daily 24h delta updates, remote CDN image fallback with background disk caching, zero-telemetry YouTube trailer playback, and progressive UI enhancement.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0006 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28) and strict local-first data isolation:
- Pure Core (`crates/engine/src/pure/bbfc.rs`): Sanitizes and maps international content ratings from TMDB to official BBFC classifications (`U`, `PG`, `12`, `15`, `18`).
- Unified Hydrator (`crates/engine/src/tmdb/details.rs`): Executes single-request TMDB hydration via `GET /3/tv/{id}?append_to_response=content_ratings,videos,watch/providers,external_ids,season/1,season/2,...` to retrieve overview, BBFC certificate, trailers, UK streaming links, external IDs, and full season/episode records in 1 round trip. Capped at 15 seasons per request to respect TMDB's 20-subquery limit.
- Delta Changes Client (`crates/engine/src/tmdb/changes.rs`): Queries TMDB `/3/tv/changes?start_date={yesterday}&end_date={today}` to detect updated series and queue them for priority hydration.
- SQLite Store (`crates/engine/src/sqlite/details.rs`): Manages `show_details`, `show_videos`, and `show_providers` tables, storing backdrop URLs, BBFC rating, YouTube trailer key, JustWatch UK streaming links, upcoming schedule columns (`next_episode_air_date`, `next_episode_season`, `next_episode_number`, `next_episode_name`), and `needs_update` / `priority` flags on `shows`, guaranteeing sub-10ms local reads, atomic multi-table upsert transactions, watch history preservation, SQLite priority queue persistence, and non-regressing delta updates where already-enriched shows retain `metadata_status = 1`.
- 3-Lane Worker Coordinator (`crates/backend/src/worker.rs`): Orchestrates Lane 1 (Priority Metadata Channel for user clicks & 24h delta `needs_update = 1`), Lane 2 (Background Catalog Metadata Queue sweeping `shows` by `priority DESC, popularity DESC`), and Lane 3 (Background Image Cache Queue sweeping posters/backdrops by `popularity DESC`).
- REST Routing (`crates/backend/src/routes/shows.rs`): Serves `GET /api/v1/shows/:id` by reading from local SQLite in <10ms. If unhydrated, immediately dispatches the show ID to the Priority Metadata Channel. Exposes `pending_updates` in `/api/v1/catalog/status`.
- Progressive UI & Media Hub (`crates/frontend/src/pages/show_detail.rs`): Renders full-width backdrop hero (with remote CDN fallback), prominent "Add to Watchlist" / "In Watchlist" toggle button, BBFC badge, UK provider launch buttons, upcoming premiere banner (`next_episode_to_air`), privacy-respecting YouTube trailer modal (`youtube-nocookie.com`), and interactive season accordions with instant watch toggles. Header status indicator displays a transient update badge (`"Updating (N shows)..."`) without regressing the 100% catalog baseline and applies anti-flicker hysteresis. Settings modal displays a single unified progress bar with direct status indicators.

### 2.2 Interface Contracts (RE-29)
- `ShowDetailStore` Trait (`crates/engine/src/traits.rs`):
  - `async fn get_show_detail(&self, show_id: &str) -> Result<Option<RichShowDetail>, EngineError>`
  - `async fn upsert_rich_show_detail(&self, detail: &RichShowDetail) -> Result<(), EngineError>`
  - `async fn get_unhydrated_shows_by_popularity(&self, limit: usize) -> Result<Vec<String>, EngineError>`
  - `async fn mark_show_stale_for_delta(&self, show_ids: &[String]) -> Result<usize, EngineError>`
  - `async fn record_attempt_timestamp(&self, show_id: &str) -> Result<(), EngineError>`
- `RichShowHydrator` Trait (`crates/engine/src/traits.rs`):
  - `async fn fetch_unified_show_detail(&self, show_id: &str) -> Result<RichShowDetail, EngineError>`
- `TmdbChangesClient` Trait (`crates/engine/src/traits.rs`):
  - `async fn fetch_changed_show_ids(&self, start_date: &str, end_date: &str) -> Result<Vec<String>, EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct RichShowDetail { pub id: String, pub title: String, pub overview: Option<String>, pub backdrop_url: Option<String>, pub poster_url: Option<String>, pub bbfc_rating: Option<String>, pub trailer: Option<TrailerMetadata>, pub uk_providers: Vec<ProviderDeepLink>, pub seasons: Vec<SeasonSummary>, pub episodes: Vec<EpisodeRecord>, pub next_episode_to_air: Option<NextEpisodeAirInfo>, pub status: String, pub last_hydrated_at: Option<String>, pub is_hydrated: bool, pub in_watchlist: bool }`
  - `pub struct NextEpisodeAirInfo { pub air_date: String, pub season_number: u32, pub episode_number: u32, pub name: String }`
  - `pub struct TrailerMetadata { pub site: String, pub key: String, pub name: String }`
  - `pub struct ProviderDeepLink { pub provider_id: u32, pub provider_name: String, pub logo_url: Option<String>, pub stream_url: String, pub is_subscription: bool }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `ShowDetailStore` | Real impl: `crates/engine/src/sqlite/details.rs` | Test double: `crates/engine/src/mock_details.rs`
- TMDB HTTP I/O (Unified Hydrator): Trait: `RichShowHydrator` | Real impl: `crates/engine/src/tmdb/details.rs` | Test double: `crates/engine/src/tmdb/mock_details.rs`
- TMDB Changes I/O (Delta Sweeper): Trait: `TmdbChangesClient` | Real impl: `crates/engine/src/tmdb/changes.rs` | Test double: `crates/engine/src/tmdb/mock_changes.rs`
- External OS Dispatch: Trait: `BrowserLauncher` | Real impl: `crates/frontend/src/utils/browser.rs` | Test double: `crates/frontend/tests/mock_browser.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- REST Show Details Endpoint:
  - Parent Mount File: `crates/backend/src/lib.rs` (mounted via `crates/backend/src/routes/shows.rs` and `crates/backend/src/state.rs`)
  - Mount Point / Shell: Axum Router at `/api/v1/shows/:id`
  - Route / Command: `GET /api/v1/shows/:id`
  - Call-Chain Trace: `Axum App Router -> routes::shows::get_show_detail -> ShowDetailStore::get_show_detail -> SQLite Query -> (if unhydrated) Priority Queue Dispatch -> HTTP 200 OK`
  - Event / Trigger: Client navigation to `/shows/:id` or header search selection.
  - Visual Mock Reference: Wireframe in Specification S0006 Section 2.3.
- Show Detail View Route:
  - Parent Mount File: `crates/frontend/src/app.rs` (mounted at dynamic route `#/shows/:id`)
  - Mount Point / Shell: Dynamic Page Route in Frontend Router
  - Route / Command: `#/shows/:id`
  - Call-Chain Trace: `App Shell Router (app.rs) -> ShowDetailPage -> GET /api/v1/shows/:id -> Immediate Partial Local Render -> Priority Channel Dispatch -> Reactive State Upgrade -> Hero with Watchlist Button, Accordions, Trailer Modal, Next Episode Banner`
  - Event / Trigger: User clicks any pure poster card anywhere across the app.
  - Visual Mock Reference: Wireframe in Specification S0006 Section 2.3.

### 2.5 Hyrum's Law Awareness
- Giant Shows (>15 Seasons): Capped at 15 appended seasons per HTTP request to prevent TMDB 400 rejection from the 20-subquery ceiling.
- Terminal 404s & 100% Completion Math: Deleted TMDB shows are marked `metadata_status = -1` (`Unavailable`) and removed from queues. Shows with `metadata_status = 1` or `metadata_status = -1` count as resolved, allowing catalog completion to reach 100%.
- Non-Regressing Delta Updates: 24h delta updates mark shows with `needs_update = 1` and `priority = 1` while preserving existing `metadata_status = 1`. Catalog completion remains at 100% while active updates are displayed via a transient badge.
- Anti-Flicker Status Dot: The header status dot uses a 3-poll debounce latch preventing red-green strobe effects on transient network jitter.
- Transient Failure Resilience: Network timeouts leave `metadata_status = 0` and update `last_attempted_at = CURRENT_TIMESTAMP`, backing off for 5 minutes to prevent head-of-line blocking.
- User Watch History Invariant: Episode delta updates use `ON CONFLICT DO UPDATE`, preserving existing `user_watch_history` rows.
- Zero-Episode Pre-Release Shows: Progress engines guard against `total_episodes == 0` with safe 0.0% defaults without division-by-zero panics.
- Database Concurrency: Individual show transactions in WAL mode yield (`yield_now()`) between commits, guaranteeing UI queries never experience `SQLITE_BUSY`.
- Missing BBFC ratings default gracefully to "Unrated" without shifting the layout of the hero metadata strip.
- Trailer playback strictly uses `https://www.youtube-nocookie.com/embed/{key}` to prevent third-party tracking cookies.
- Navigating to `/shows/:id` while offline will never block, fail, or timeout: it immediately serves cached SQLite data.
- Uncached image requests immediately fall back to remote TMDB CDN URLs, preventing broken images during initial catalog ingestion.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `leptos`). No new unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Sub-10ms Local Show Detail Retrieval]: GIVEN a show in SQLite, WHEN user visits `/shows/:id`, THEN local SQLite data SHALL render in under 10ms without blocking on outbound network requests.
- [Detail Page Watchlist Toggle]: GIVEN a show rendered on `/shows/:id`, WHEN user clicks "Add to Watchlist", THEN the show SHALL be atomically added to SQLite `watchlist` and button state updated.
- [Priority Lane JIT Hydration]: GIVEN an unhydrated show visited by the user, WHEN the detail route is called, THEN the show ID SHALL be dispatched to the priority queue and hydrated via `append_to_response` ahead of the background sweep.
- [Zero-Network Offline Integrity]: GIVEN the machine is disconnected from the internet, WHEN user browses any show detail page, THEN the page SHALL render cleanly from SQLite without errors, warnings, or empty screens.
- [Single-Request Unified Hydration]: GIVEN network connected, WHEN the unified hydrator runs, THEN backdrop, BBFC rating, trailer key, UK provider links, and season/episode records SHALL all be acquired in a single TMDB HTTP request and committed to SQLite in one transaction.
- [Giant Series Append Clamping]: GIVEN a series with 30 seasons, WHEN hydrated, THEN the hydrator SHALL clamp appended seasons to 15 per request and avoid TMDB query rejection.
- [Terminal 404 Removal & 100% Math]: GIVEN a deleted show returning 404 from TMDB, WHEN hydrated, THEN it SHALL be marked unavailable (`metadata_status = -1`) and counted as resolved toward 100% completion.
- [Non-Regressing Delta Progress]: GIVEN catalog at 100%, WHEN 24h delta flags 15 shows for re-hydration, THEN catalog progress SHALL remain 100% and UI SHALL display an active update badge without dropping to 99%.
- [Anti-Flicker Header Hysteresis]: GIVEN transient network jitter during polling, WHEN a single poll drops, THEN the status indicator dot SHALL maintain its connected state and only turn red after three consecutive failures over 10 seconds.
- [Transient Network Outage Backoff]: GIVEN network connection loss, WHEN the worker catches a timeout, THEN the show SHALL remain pending (`metadata_status = 0`) with `last_attempted_at` recorded and worker backoff triggered.
- [Watch History Preservation]: GIVEN existing watched episodes in `user_watch_history`, WHEN a show receives delta updates with new seasons, THEN all existing watched records SHALL remain intact.
- [Zero Episode Pre-Release Handling]: GIVEN an announced show with 0 episodes, WHEN detail renders, THEN progress SHALL safely calculate 0.0% without division-by-zero errors.
- [Next Episode Upcoming Awareness]: GIVEN a returning show with an upcoming episode scheduled, WHEN detail loads from SQLite, THEN `next_episode_to_air` SHALL display the air date and episode number in the detail hero.
- [Zero-Telemetry Trailer Modal]: GIVEN an active trailer, WHEN modal opens, THEN the iframe src SHALL strictly point to `https://www.youtube-nocookie.com/embed/{key}`.
- [UK Provider Deep Link Dispatch]: GIVEN user clicks a streaming provider badge, WHEN dispatched, THEN system browser SHALL launch the exact UK provider streaming URL via `BrowserLauncher`.
- [Daily Changes Delta Priority Ingestion]: GIVEN shows updated in the last 24h on TMDB, WHEN the delta sweeper runs, THEN matching local shows SHALL be prioritized for hydration ahead of the general catalog sweep.

### 3.2 Provable Properties (Invariants)
- P-1 (Offline Render Safety): Navigation to `/shows/:id` SHALL never throw an uncaught panic, trigger a synchronous blocking network call, or render a blank screen, regardless of network connectivity or hydration state.
- P-2 (Trailer Privacy Invariant): All embedded trailer iframes SHALL strictly originate from `youtube-nocookie.com`.
- P-3 (Sub-10ms Local Access): Cached show details in SQLite SHALL return in < 10 milliseconds.
- P-4 (Atomic Commit Invariant): Show details, videos, providers, seasons, and episodes from a unified hydration call SHALL be committed in a single atomic database transaction.
- P-5 (Queue Durability Invariant): All queue priority states and hydration progress SHALL be durably stored in SQLite, surviving application restarts without data loss.
- P-6 (Non-Regressing Catalog Completion): Delta updates SHALL never decrement the catalog enrichment percentage below 100%.

## 4. SUCCESS CRITERIA
- Show Detail page renders cinematic hero, interactive "Add to Watchlist" button, official BBFC badge, UK provider links, next episode upcoming banner, and trailer modal.
- All detail page views read locally from SQLite in <10ms, rendering immediately with CDN fallback images.
- Unhydrated show navigation dispatches instant priority hydration and reactively upgrades page content upon completion.
- Full catalog sweep runs in background ordered by priority and popularity without redundant HTTP calls, and smoothly idles when complete.
- Catalog progress reaches and maintains 100% completion even with unavailable shows, with active updates displayed via a non-regressing transient badge.
- All quality gates pass cleanly.
