# B001: Watchlist & Pure Card Design ("Up Next" Progress Engine)

## 1. OBJECTIVE
- INTENT: Implement local-first watchlist management, season/episode progress tracking with a pure "Up Next" calculation engine, universal minimalist Pure Card Design across the application, and episode prefetching telemetry in Settings, satisfying Specification S0005.
- GOAL: Deliver sub-16ms offline watch status toggling, automatic "Up Next" episode resolution, controlled batch episode prefetching, episode prefetch progress reporting in Settings UI, and pure visual poster cards with subtle provider micro-badges, backed by local SQLite storage.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0005 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core (`crates/engine/src/pure/up_next.rs`): Side-effect-free calculation of watch completion percentages and deterministic "Up Next" episode resolution.
- SQLite Store (`crates/engine/src/sqlite/watchlist.rs` and `crates/engine/src/sqlite/catalog.rs`): Encapsulates tables `watchlist`, `seasons`, `episodes`, `user_watch_history`, and column `shows.episodes_status` with composite index `idx_shows_episodes_pacing`, providing atomic batch mutations, priority queue queries, and `shows_with_episodes` telemetry counts.
- Batch Episode Prefetcher (`crates/engine/src/tmdb/episodes.rs`): Controlled batch TMDB prefetcher with rate-limit delay pacing and bulk SQLite persistence. Supports dual ingestion: priority channel for watchlist shows and background queue for catalog shows.
- REST Routing (`crates/backend/src/routes/watchlist.rs` and `crates/backend/src/routes/catalog.rs`): Provides `GET /api/v1/watchlist`, `POST /api/v1/watchlist/:id`, `DELETE /api/v1/watchlist/:id`, `POST /api/v1/watch/episode`, `POST /api/v1/watch/season`, `POST /api/v1/watch/reset`, and serves episode telemetry via `GET /api/v1/catalog/status`.
- Episode Telemetry & Settings UI (`crates/frontend/src/components/settings/catalog_status.rs`): Renders real-time "Episodes & Seasons" progress row alongside Metadata and Images in the Settings Modal.
- Universal Pure Show Card (`crates/frontend/src/components/card.rs`): Standalone visual component rendering 2:3 poster artwork, subtle top-left provider micro-badge, subtle top-right hover watchlist toggle, ultra-thin bottom progress bar, title, and dynamic episode context subtitle (`S{s}:E{e} • {title}` or season count), strictly omitting broadcast clock air times, redundant free-to-air tags, and text button links.
- Watchlist Hub (`crates/frontend/src/components/watchlist.rs`): Renders `/watchlist` with 4-state surface (empty, loading, populated, error), preserving `.watchlist-container` root class for Playwright E2E compatibility.

### 2.2 Interface Contracts (RE-29)
- `WatchlistStore` Trait (`crates/engine/src/traits/watchlist.rs`):
  - `async fn get_watchlist(&self) -> Result<Vec<WatchlistEntry>, EngineError>`
  - `async fn add_to_watchlist(&self, show_id: &str) -> Result<(), EngineError>`
  - `async fn remove_from_watchlist(&self, show_id: &str) -> Result<(), EngineError>`
  - `async fn is_in_watchlist(&self, show_id: &str) -> Result<bool, EngineError>`
  - `async fn get_show_progress(&self, show_id: &str) -> Result<Option<ShowProgress>, EngineError>`
  - `async fn set_episode_watched(&self, show_id: &str, season_num: u32, ep_num: u32, watched: bool) -> Result<(), EngineError>`
  - `async fn set_season_watched(&self, show_id: &str, season_num: u32, watched: bool) -> Result<(), EngineError>`
  - `async fn reset_show_progress(&self, show_id: &str) -> Result<(), EngineError>`
  - `async fn get_shows_missing_episodes(&self, limit: usize) -> Result<Vec<String>, EngineError>`
  - `async fn upsert_seasons_and_episodes_bulk(&self, show_id: &str, seasons: &[SeasonSummary], episodes: &[EpisodeRecord]) -> Result<(), EngineError>`
  - `async fn mark_episodes_status(&self, show_id: &str, status: EpisodeSyncStatus) -> Result<(), EngineError>`
- `CatalogStats` DTO (`crates/shared/src/models/mod.rs`):
  - `pub struct CatalogStats { pub total_shows: u64, pub detailed_shows: u64, pub last_synced_at: Option<String>, pub cached_images: u64, pub total_images: u64, pub shows_with_episodes: u64 }`
- DTOs (in `crates/shared/src/models/watchlist.rs` and `crates/shared/src/models/mod.rs`):
  - `pub struct WatchlistEntry { pub show_id: String, pub title: String, pub poster_url: Option<String>, pub progress: ShowProgress, pub in_watchlist: bool, pub provider_name: Option<String>, pub provider_id: Option<String> }`
  - `pub struct ShowProgress { pub total_episodes: u32, pub watched_episodes: u32, pub percentage: f32, pub up_next: Option<UpNextEpisode>, pub is_completed: bool }`
  - `pub struct UpNextEpisode { pub season_number: u32, pub episode_number: u32, pub title: String, pub air_date: Option<String> }`
  - `pub struct SeasonSummary { pub season_number: u32, pub episode_count: u32, pub name: String }`
  - `pub struct EpisodeRecord { pub show_id: String, pub season_number: u32, pub episode_number: u32, pub name: String, pub air_date: Option<String>, pub overview: Option<String> }`
  - `pub enum EpisodeSyncStatus { Pending, InProgress, Completed, Unavailable }`
  - `pub enum EpisodePrefetchOutcome { Success { episodes_stored: u32 }, AlreadyCurrent, OfflineQueued, Unavailable }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `WatchlistStore` | Real impl: `crates/engine/src/sqlite/watchlist.rs` | Test double: `crates/engine/src/mock/watchlist.rs`
- Catalog Telemetry I/O: Trait: `CatalogStore` | Real impl: `crates/engine/src/sqlite/catalog.rs` | Test double: `crates/engine/src/mock/catalog.rs`
- Network I/O (Episode Ingestion): Struct: `EpisodePrefetcher` | HTTP client: `reqwest::Client` with rate-limit delay | Test double: `crates/engine/tests/tmdb_episode_tests.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Watchlist & Progress REST Endpoints:**
  - Parent Mount File: `crates/backend/src/lib.rs`
  - Mount Point / Shell: Axum App Router
  - Route / Command: `/api/v1/watchlist`, `/api/v1/watchlist/:id`, `/api/v1/watch/episode`, `/api/v1/watch/season`, `/api/v1/watch/reset`
  - Call-Chain Trace: `Axum App Router -> routes::watchlist::* -> WatchlistStore::* -> SQLite Store`
  - Event / Trigger: Client navigation or user clicking watch toggle.
- **Background Episode Prefetch Worker Orchestration:**
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: Tokio background task supervisor (`spawn_episode_prefetch_worker`)
  - Route / Command: App Boot daemon
  - Call-Chain Trace: `App Boot -> spawn_episode_prefetch_worker -> EpisodePrefetcher::run_batch_cycle -> store.get_shows_missing_episodes -> TMDB API -> store.upsert_seasons_and_episodes_bulk`
  - Event / Trigger: App startup and periodic queue wakeups.
- **Episode Prefetch Telemetry in Settings UI:**
  - Parent Mount File: `crates/frontend/src/components/settings/catalog_status.rs` and `crates/frontend/src/components/settings/mod.rs`
  - Mount Point / Shell: Settings Modal -> Catalog Status section
  - Route / Command: `GET /api/v1/catalog/status`
  - Call-Chain Trace: `Header Settings Button -> Settings Modal -> CatalogStatus Component -> GET /api/v1/catalog/status -> CatalogStats.shows_with_episodes -> Progress Bar Rendering`
  - Event / Trigger: User opens Settings modal or periodic catalog polling.
- **Universal Pure Card Component:**
  - Parent Mount File: `crates/frontend/src/components/mod.rs`
  - Mount Point / Shell: Reusable Component in `crates/frontend/src/components/card.rs`
  - Route / Command: Component import
  - Call-Chain Trace: `WatchlistView / ScheduleView / HomeView -> PureShowCard -> on_toggle_watchlist`
  - Event / Trigger: Rendered in card grids across views.
- **Watchlist View Route:**
  - Parent Mount File: `crates/frontend/src/components/mod.rs` and `crates/frontend/src/lib.rs` (mounted at `#watchlist`)
  - Mount Point / Shell: Main Content Container (`.watchlist-container`)
  - Route / Command: Route `#watchlist`
  - Call-Chain Trace: `App Shell Router -> WatchlistView -> GET /api/v1/watchlist -> Grid of PureShowCards`
  - Event / Trigger: User clicks header `[Watchlist]` tab.
  - Visual Mock Reference: Specification S0005 Section 2.3 ASCII Mock.

### 2.5 Hyrum's Law Awareness
- Progress calculations always round to one decimal place to avoid floating-point display jitter in progress bars.
- Marking an unreleased episode watched is permitted, but "Up Next" always resolves to the lowest un-watched episode number by season order.
- Existing Playwright E2E tests assert on `.watchlist-container`; the new `WatchlistView` MUST keep this CSS class on its outer container element.
- Adding `shows_with_episodes` to `CatalogStats` uses `#[serde(default)]` so that any existing deserializers default to 0 without breaking backwards compatibility.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `leptos`, `futures`). No new unapproved external dependencies.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Sub-16ms Offline Progress Toggle]: GIVEN an episode in SQLite, WHEN user toggles watch state while offline, THEN SQLite updates and progress recomputes in under 16 milliseconds without network requests.
- [Atomic Season Check-Off]: GIVEN a season with 10 episodes, WHEN user marks season watched, THEN all 10 episodes update in SQLite in a single transaction and progress reaches 100%.
- [Deterministic Up Next Computation]: GIVEN S01E01 and S01E02 are watched, WHEN Up Next is computed, THEN it SHALL return S01E03 as the next episode with its title.
- [Pure Card Visual Design & Provider Micro-Badge]: GIVEN any show rendered via `PureShowCard` with provider info, WHEN DOM is inspected, THEN a discrete top-left provider micro-badge SHALL be present on the poster and zero linear air times or text CTA buttons SHALL exist on the card surface.
- [Episode Prefetch Telemetry Accuracy]: GIVEN a database with 100 shows where 25 have `episodes_status = 2`, WHEN `get_catalog_stats` is requested, THEN `shows_with_episodes` SHALL equal 25 and the Settings Modal SHALL display the progress bar matching 25%.
- [Batch Episode Ingestion With Concurrency Control]: GIVEN 50 catalog shows missing episodes, WHEN `EpisodePrefetcher` runs a batch cycle, THEN it fetches TMDB with controlled concurrency and bulk-commits seasons and episodes to SQLite.
- [Priority Watchlist Ingestion]: GIVEN a show added directly to Watchlist, WHEN `prefetch_show_episodes` is invoked, THEN it processes immediately ahead of the background catalog sweep.
- [Watch History Reset]: GIVEN a show with 8 watched episodes, WHEN user triggers reset progress, THEN all watch history is deleted and progress returns to 0% with S01E01 Up Next.

### 3.2 Provable Properties (Invariants)
- P-1 (Progress Bounds): Calculated watch progress percentage SHALL strictly satisfy `0.0 <= percentage <= 100.0`.
- P-2 (Watch History Idempotency): Episode watch state toggles SHALL be idempotent; no duplicate records shall exist in `user_watch_history`.
- P-3 (Offline Operation Invariant): Watchlist mutations and Up Next calculations SHALL complete successfully from SQLite when disconnected from the internet.
- P-4 (Bounded Ingestion Concurrency): Concurrent network requests in `EpisodePrefetcher` SHALL never exceed the configured concurrency limit.
- P-5 (Telemetry Monotonicity): As episode prefetching succeeds, `shows_with_episodes` reported by `CatalogStats` SHALL non-negatively increase up to `total_shows`.

## 4. SUCCESS CRITERIA
- Watchlist and watch history are stored locally in SQLite with sub-16ms mutations.
- Batch episode prefetch worker systematically populates seasons and episodes for catalog and watchlist shows.
- Up Next calculation accurately pinpoints the next unwatched episode across seasons.
- Episode prefetch telemetry is visible in the Settings modal with real-time reactive progress.
- Universal `PureShowCard` renders clean artwork, subtle provider micro-badge, and dynamic episode title without button clutter.
- All quality gates (`cargo test`, `cargo clippy`, `cargo fmt`, `npx playwright test`) pass cleanly.
