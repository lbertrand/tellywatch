# B001: Watchlist & Pure Card Design ("Up Next" Progress Engine)

## 1. OBJECTIVE
- INTENT: Implement local-first watchlist management, season/episode progress tracking with a pure "Up Next" calculation engine, and establish the universal minimalist Pure Card Design across the entire application, satisfying Specification S0005.
- GOAL: Deliver sub-16ms offline watch status toggling, automatic "Up Next" episode resolution, and pure visual poster cards free of colored badges or button noise, backed by local SQLite storage and JIT TMDB season hydration.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes S0005 into modular vertical slices respecting single responsibility (<500 lines per file per RE-28):
- Pure Core (`crates/engine/src/pure/up_next.rs`): Side-effect-free calculation of watch completion percentages and deterministic "Up Next" episode resolution.
- SQLite Store (`crates/engine/src/sqlite/watchlist.rs`): Encapsulates tables `watchlist`, `seasons`, `episodes`, and `user_watch_history`, with atomic batch mutations for season check-offs and progress rollbacks.
- JIT Episode Hydrator (`crates/engine/src/tmdb/episodes.rs`): Implements `EpisodeHydrator` calling TMDB `/3/tv/{id}/season/{season_number}` to cache episode listings on demand, with a persistent `pending_hydration` flag in SQLite for offline auto-sync on reconnect.
- REST Routing (`crates/backend/src/routes/watchlist.rs`): Provides `GET /api/v1/watchlist`, `POST /api/v1/watchlist/:id`, `DELETE /api/v1/watchlist/:id`, `POST /api/v1/watch/episode`, `POST /api/v1/watch/season`, and `POST /api/v1/watch/reset`.
- Universal Pure Show Card (`crates/frontend/src/components/card.rs`): Standalone visual component rendering 2:3 poster artwork, title, subtle top-right hover watchlist toggle, and thin bottom progress bar, strictly omitting badge pills and air times.
- Watchlist Hub (`crates/frontend/src/components/watchlist.rs`): Renders `/watchlist` with empty, loading, populated, and error states, sorted by in-progress titles first.

### 2.2 Interface Contracts (RE-29)
- `WatchlistStore` Trait (`crates/engine/src/traits.rs`):
  - `async fn get_watchlist(&self) -> Result<Vec<WatchlistEntry>, EngineError>`
  - `async fn add_to_watchlist(&self, show_id: &str) -> Result<(), EngineError>`
  - `async fn remove_from_watchlist(&self, show_id: &str) -> Result<(), EngineError>`
  - `async fn is_in_watchlist(&self, show_id: &str) -> Result<bool, EngineError>`
  - `async fn get_show_progress(&self, show_id: &str) -> Result<Option<ShowProgress>, EngineError>`
  - `async fn set_episode_watched(&self, show_id: &str, season_num: u32, ep_num: u32, watched: bool) -> Result<(), EngineError>`
  - `async fn set_season_watched(&self, show_id: &str, season_num: u32, watched: bool) -> Result<(), EngineError>`
  - `async fn reset_show_progress(&self, show_id: &str) -> Result<(), EngineError>`
  - `async fn upsert_seasons_and_episodes(&self, show_id: &str, seasons: &[SeasonSummary], episodes: &[EpisodeRecord]) -> Result<(), EngineError>`
  - `async fn get_pending_hydration_shows(&self) -> Result<Vec<String>, EngineError>`
  - `async fn mark_show_hydrated(&self, show_id: &str) -> Result<(), EngineError>`
- `EpisodeHydrator` Trait (`crates/engine/src/traits.rs`):
  - `async fn hydrate_show_episodes(&self, show_id: &str, store: &dyn WatchlistStore) -> Result<HydrationOutcome, EngineError>`
- DTOs (in `crates/shared/src/models.rs`):
  - `pub struct WatchlistEntry { pub show_id: String, pub title: String, pub poster_url: Option<String>, pub progress: ShowProgress, pub in_watchlist: bool }`
  - `pub struct ShowProgress { pub total_episodes: u32, pub watched_episodes: u32, pub percentage: f32, pub up_next: Option<UpNextEpisode>, pub is_completed: bool }`
  - `pub struct UpNextEpisode { pub season_number: u32, pub episode_number: u32, pub title: String, pub air_date: Option<String> }`
  - `pub struct SeasonSummary { pub season_number: u32, pub episode_count: u32, pub name: String }`
  - `pub struct EpisodeRecord { pub show_id: String, pub season_number: u32, pub episode_number: u32, pub name: String, pub air_date: Option<String>, pub overview: Option<String> }`
  - `pub struct WatchedEpisode { pub season_number: u32, pub episode_number: u32, pub watched_at: u64 }`
  - `pub enum HydrationOutcome { Hydrated { episodes_stored: u32 }, AlreadyCurrent, OfflineQueued }`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `WatchlistStore` | Real impl: `engine/src/sqlite/watchlist.rs` | Test double: `engine/src/mock.rs`
- Network I/O (Episode Hydration): Trait: `EpisodeHydrator` | Real impl: `engine/src/tmdb/episodes.rs` | Test double: `engine/src/tmdb/mock_episodes.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Watchlist & Progress REST Endpoints:
  - Parent Mount File: `crates/backend/src/lib.rs` (mounted in router via `crates/backend/src/routes/watchlist.rs` and `crates/backend/src/state.rs`)
  - Mount Point / Shell: Axum App Router
  - Routes: `/api/v1/watchlist`, `/api/v1/watchlist/:id`, `/api/v1/watch/episode`, `/api/v1/watch/season`, `/api/v1/watch/reset`
  - Call-Chain Trace: `Axum App Router -> routes::watchlist::get_watchlist -> WatchlistStore::get_watchlist -> SQLite`
  - Event / Trigger: Client navigation to `/watchlist` or user clicking watch toggle.
- Universal Pure Card Component:
  - Parent Mount File: `crates/frontend/src/components/mod.rs` (exported for use across views)
  - Mount Point / Shell: Reusable Component in `crates/frontend/src/components/card.rs`
  - Call-Chain Trace: `WatchlistView / HomeView -> PureShowCard -> on_toggle_watch / on_card_click`
  - Event / Trigger: Rendered in card grids and carousels.
- Watchlist View Route:
  - Parent Mount File: `crates/frontend/src/app.rs` (mounted at `#watchlist` / `/watchlist`)
  - Mount Point / Shell: Main Content Container
  - Call-Chain Trace: `App Shell Router -> WatchlistView -> GET /api/v1/watchlist -> Grid of PureShowCards`
  - Event / Trigger: User clicks header `[Watchlist]` tab.

### 2.5 Hyrum's Law Awareness
- Progress calculations always round to one decimal place to avoid floating-point display jitter in progress bars.
- Marking an unreleased episode watched is permitted (e.g. advance screener viewing), but "Up Next" always resolves to the lowest un-watched episode number by season order.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `leptos`). No new unapproved external dependencies are introduced.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Sub-16ms Offline Progress Toggle]: GIVEN an episode in SQLite, WHEN user toggles watch state while offline, THEN SQLite updates and progress recomputes in under 16 milliseconds without network requests.
- [Atomic Season Check-Off]: GIVEN a season with 10 episodes, WHEN user marks season watched, THEN all 10 episodes update in SQLite in a single transaction and progress reaches 100%.
- [Deterministic Up Next Computation]: GIVEN S01E01 and S01E02 are watched, WHEN Up Next is computed, THEN it SHALL return S01E03 as the next episode.
- [Pure Card Visual Isolation]: GIVEN any show rendered via `PureShowCard`, WHEN DOM is inspected, THEN zero colored provider badges, linear air times, or text buttons SHALL exist on the card surface.
- [Offline JIT Hydration Queue]: GIVEN network disconnected, WHEN user adds a show to Watchlist, THEN the show is saved to SQLite with `pending_hydration = true` and displays available local catalog metadata.
- [Auto-Hydrate on Reconnect]: GIVEN a show with `pending_hydration = true`, WHEN network becomes available and hydrator runs, THEN seasons and episodes SHALL be fetched from TMDB and stored in SQLite.
- [Watch History Reset]: GIVEN a show with 8 watched episodes, WHEN user triggers reset progress, THEN all watch history is deleted and progress returns to 0% with S01E01 Up Next.

### 3.2 Provable Properties (Invariants)
- P-1 (Progress Bounds): Calculated watch progress percentage SHALL strictly satisfy `0.0 <= percentage <= 100.0`.
- P-2 (Watch History Idempotency): Episode watch state toggles SHALL be idempotent; no duplicate records shall exist in `user_watch_history`.
- P-3 (Offline Operation Invariant): Watchlist mutations and Up Next calculations SHALL complete successfully from SQLite when disconnected from the internet.

## 4. SUCCESS CRITERIA
- Watchlist and watch history are stored locally in SQLite with sub-16ms mutations.
- Up Next calculation accurately pinpoints the next unwatched episode across seasons.
- Universal `PureShowCard` renders clean artwork and progress without badge clutter.
- All quality gates (`cargo test`, `cargo clippy`, `cargo fmt`) pass cleanly.
