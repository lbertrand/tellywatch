# B001: Unified UK Show Availability Resolver & Watch Category Engine

## 1. OBJECTIVE
- INTENT: Architect and wire a single pure availability engine (`ShowAvailabilityResolver`) and batched `ShowAvailabilityStore` trait across `shared`, `engine`, `backend`, and `frontend`, ensuring every surface reads from one canonical `ShowAvailability` model and retiring all legacy `"lane"` nomenclature.
- GOAL: Deliver deterministic, timezone-accurate (`Europe/London`) UK episode availability resolution, unified `WatchCategory` priority sorting/filtering, consistent `AvailabilityBadge` and hero `next_uk_release` projection, zero Season 0 or TBA stub leakage, and comprehensive unit, SQLite, live-DB audit, and Playwright E2E coverage.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
```mermaid
flowchart LR
    subgraph Engine["crates/engine"]
        L["SqliteEngine<br/>(200-ID batched SQLite loader)"] --> I["ShowAvailabilityInput<br/>(plain facts, season > 0 only)"]
        I --> R["ShowAvailabilityResolver::resolve<br/>(pure, uk_today injected)"]
        R --> O["ShowAvailability<br/>(shared DTO)"]
    end
    O --> W["WatchlistStore::get_watchlist<br/>WatchlistEntry.availability"]
    O --> D["DashboardStore::get_continue_watching<br/>AvailableNow { in_progress: true }"]
    O --> S["ShowDetailStore::get_show_detail<br/>RichShowDetail.availability"]
    O --> E["WatchlistStore::get_show_seasons<br/>EpisodeDetail.regional_date"]
    W & D & S & E --> C["crates/frontend: render only<br/>(PureShowCard, WatchlistView, HomeView, HeroBanner, SeasonTabsSection)"]
```

- **`crates/shared`**:
  - `src/models/availability.rs`: Canonical output models (`DateSource`, `RegionalDate`, `EpisodeAvailability`, `WatchCategory`, `AvailabilityBadge`, `ShowAvailability` with `"season:episode"` serde key adapter `episode_status_serde`).
  - `src/models/mod.rs`: Shared provider/network helpers (`is_global_svod_network`, `is_global_svod_provider`, `is_uk_domestic_network`, `infer_uk_provider_from_network`, `canonical_provider_display_name`, `provider_id_aliases`, `matches_subscription`, plus `WorkerStatus`).
  - `src/models/watchlist.rs` & `src/models/details.rs`: Attach `availability: Option<ShowAvailability>` on `WatchlistEntry` & `RichShowDetail`, `regional_date: Option<RegionalDate>` on `EpisodeDetail`, and `is_up_next_ready()` on `WatchlistEntry`.
- **`crates/engine`**:
  - `src/pure/availability.rs`: Pure facts (`EpisodeFact`, `ScheduleFact`, `ShowAvailabilityInput`), `Europe/London` calendar helpers (`uk_today_from_epoch_secs`, `uk_today_date_string`), and `ShowAvailabilityResolver::resolve`.
  - `src/traits/availability.rs`: Async `ShowAvailabilityStore` trait (`get_show_availability`, `get_show_availability_batch`).
  - `src/sqlite/availability.rs`: Batched SQLite loader chunking show IDs in groups of 200, filtering `season_number > 0`, loading shows/providers/episodes/schedule_items/subscriptions, and delegating decision logic strictly to `ShowAvailabilityResolver::resolve`.
  - `src/sqlite/{watchlist,details,dashboard}.rs` & `src/mock/{watchlist,mod}.rs`: Wired through `ShowAvailabilityStore`; retired `ShowRegionalAirDateContext`.
- **`crates/backend`**:
  - Exposes `WatchlistEntry`, `RichShowDetail`, and `EpisodeDetail` populated with `ShowAvailability`.
  - Renamed worker pipeline types (`CycleOutcome::{Priority, Delta, BackgroundSweep}`, `WorkerStatus`, `workers`, `WorkerTelemetry`).
- **`crates/frontend`**:
  - `utils/date.rs`: Added `uk_local_epoch_seconds` (GMT/BST) for consistent UI countdowns and date comparisons.
  - `components/card.rs`, `components/watchlist/{types,card_item}.rs`, `pages/home.rs`, `pages/show_detail/{mod,hero,seasons}.rs`: Render directly from `ShowAvailability` (`category`, `badge`, `is_caught_up`, `lacks_confirmed_uk_schedule`, `next_to_watch`, `next_uk_release`, `watch_on`, `episode_status`) with `data-category` attributes.
  - `components/header/ambient_dot.rs`, `src/app.rs`, `style/main.css`: Renamed `PipelineView`, `compute_stage_views`, `STAGE_NAMES`, `#worker-telemetry`, `.telemetry-pipeline*`.

### 2.2 Interface Contracts (RE-29)
```rust
// crates/shared/src/models/availability.rs
pub enum DateSource { UkSchedule, UkDomestic, DayAndDateSvod, BackCatalogue }

pub enum RegionalDate {
    Confirmed {
        date: String,
        air_time: Option<String>,
        network_or_provider: Option<String>,
        source: DateSource,
    },
    Unconfirmed,
    NotOnYourServices,
    Tba,
}

pub enum WatchCategory {
    AvailableNow { in_progress: bool },
    AiringSoon { date: String },
    AwaitingUkDate { in_progress: bool },
    NotOnYourServices { in_progress: bool },
    CaughtUp,
    Completed,
}

pub enum AvailabilityBadge {
    AvailableNow,
    Drops(String),
    UkDateUnconfirmed,
    NotOnYourServices,
    CaughtUp,
    Ended,
    None,
}

pub struct ShowAvailability {
    pub show_id: String,
    pub category: WatchCategory,
    pub badge: AvailabilityBadge,
    pub is_caught_up: bool,
    pub lacks_confirmed_uk_schedule: bool,
    pub next_to_watch: Option<EpisodeAvailability>,
    pub next_uk_release: Option<NextEpisodeAirInfo>,
    pub watch_on: Vec<String>,
    pub progress: ShowProgress,
    pub episode_status: BTreeMap<(u32, u32), RegionalDate>,
}

// crates/engine/src/traits/availability.rs
#[async_trait]
pub trait ShowAvailabilityStore: Send + Sync {
    async fn get_show_availability(&self, show_id: &str) -> Result<ShowAvailability, EngineError>;
    async fn get_show_availability_batch(
        &self,
        show_ids: &[String],
    ) -> Result<HashMap<String, ShowAvailability>, EngineError>;
}

// crates/engine/src/pure/availability.rs
pub struct ShowAvailabilityResolver;
impl ShowAvailabilityResolver {
    pub fn resolve(input: &ShowAvailabilityInput, uk_today: &str) -> ShowAvailability;
}
```

### 2.3 Exact Resolution Rules & Decision Matrix

#### A. Preprocessing Rules (`ResolutionContext::from_input`)
1. Filter episodes and UK schedule rows strictly to `season_number > 0`, sorting episodes by `(season_number, episode_number)` and schedule rows by `air_date`.
2. Compute `effective_gb_providers` by deduplicating `input.gb_providers` + any provider returned by `infer_uk_provider_from_network(seg, origin_country)` across comma-separated `original_network` segments.
3. Build `watch_on` from enabled `effective_gb_providers` and enabled `uk_schedule` providers matching `input.enabled_subscriptions` via `matches_subscription`, deduplicated by canonical key and sorted by `canonical_display_priority` then display name; set `has_enabled_uk_provider = !watch_on.is_empty()`.
4. Resolve `day_and_date_provider_label` by checking whether any `original_network` segment is a global SVOD whose inferred provider matches `enabled_subscriptions`, or else whether any enabled provider passes `is_global_svod_provider`.
5. Compute `is_uk_domestic = is_uk_origin_country(origin_country) || network_segments.any(is_uk_domestic_network)` (where `is_uk_domestic_network` explicitly excludes `america`/`canada`/`australia`).
6. Compute `max_dated_season` across regular episodes with valid ISO dates, and `has_any_dated_episodes = max_dated_season.is_some() || !schedule_by_ep.is_empty()`.

#### B. 8-Step Per-Episode `RegionalDate` Decision Table (`resolve_episode_date`)
Evaluated in strict priority order for every regular episode (`season_number > 0`):

| Step | Condition | Resulting `RegionalDate` |
|---|---|---|
| **1** | Enabled `uk_schedule` row exists for `(s, e)` with valid ISO date | `Confirmed { date, air_time, network_or_provider, source: UkSchedule }` |
| **2** | `uk_schedule` rows exist for `(s, e)`, all disabled (`is_enabled == false`) | `NotOnYourServices` |
| **3** | `tmdb_air_date` is `None` or invalid ISO date | `Tba` |
| **4** | `!effective_gb_providers.is_empty()` AND `!has_enabled_uk_provider` | `NotOnYourServices` |
| **5** | `is_uk_domestic == true` | `Confirmed { date: tmdb_date, air_time: None, network_or_provider: watch_on.first(), source: UkDomestic }` |
| **6** | `has_enabled_uk_provider` AND `day_and_date_provider_label.is_some()` | `Confirmed { date: tmdb_date, air_time: None, network_or_provider: Some(label), source: DayAndDateSvod }` |
| **7** | `has_enabled_uk_provider` AND (`season_number < max_dated_season` OR `is_ended_or_canceled`) AND `tmdb_date <= uk_today` | `Confirmed { date: tmdb_date, air_time: None, network_or_provider: watch_on.first(), source: BackCatalogue }` |
| **8** | Foreign ongoing latest/future season with no UK schedule evidence | `Unconfirmed` |

#### C. Show-Level Category, Badge, Progress & Hero Resolution
```mermaid
flowchart TD
    A["Regular episodes only (season > 0)"] --> B{"Unwatched non-TBA (or undated catalog)?"}
    B -- No --> C{"Status Ended/Canceled?"}
    C -- Yes --> Completed
    C -- No --> D{"regular_episodes empty?"}
    D -- Yes --> AW0["AwaitingUkDate { in_progress: false } / Badge::None"]
    D -- No --> CU1["CaughtUp"]
    B -- Yes --> N["selected_next = earliest unwatched"]
    N --> R{"RegionalDate of selected_next"}
    R -- "Confirmed <= uk_today" --> AN["AvailableNow { in_progress: watched > 0 }"]
    R -- "Confirmed > uk_today" --> AS["AiringSoon { date }"]
    R -- "Unconfirmed / Tba" --> AW["AwaitingUkDate { in_progress } (None badge if undated catalog)"]
    R -- NotOnYourServices --> NO["NotOnYourServices { in_progress }"]
```

- **Progress denominator (`total_episodes`)**: When `has_any_dated_episodes` is true, counts episodes where `watched || is_confirmed_on_or_before(rd, uk_today)`. Otherwise counts `regular_episodes.len()`.
- **Caught-up flag (`caught_up_so_far`)**: `watched_episodes > 0 && all_available_confirmed_watched && !is_ended_or_canceled`.
- **Hero `next_uk_release`**: Earliest candidate (`air_date` ascending, then `(season_number, episode_number)`) across `regular_episodes`, enabled `uk_schedule` rows (`season > 0`), and `tmdb_next_episode` (`season > 0`) whose resolved `RegionalDate` is `Confirmed { date >= uk_today, .. }`. Inherits linear broadcast `air_time` / `network_name` from the latest enabled (or UK domestic) `uk_schedule` row if absent, falling back to `watch_on.first()`.

### 2.4 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- **Availability Store**: Trait: `ShowAvailabilityStore` | Real impl: `crates/engine/src/sqlite/availability.rs` | Test doubles: `crates/engine/src/mock/watchlist.rs`, `crates/engine/src/mock/mod.rs`
- **Pure Clock Boundary**: `uk_today: &str` passed into `ShowAvailabilityResolver::resolve`; `uk_today_from_epoch_secs(epoch_secs)` computes `Europe/London` calendar dates deterministically.

### 2.5 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Watchlist & Episodes**: `WatchlistStore::get_watchlist` & `get_show_seasons` (`crates/engine/src/sqlite/watchlist.rs`) -> `GET /api/v1/watchlist` & `/api/v1/shows/:id/seasons` -> `WatchlistView` (`crates/frontend/src/components/watchlist/{types,card_item,mod}.rs`: partitions `Completed` into `"Ended & Completed"` archive and ongoing caught-up shows without a confirmed drop into collapsible `"Caught Up"` bar directly above it, moving back into the active grid once `AiringSoon` or `AvailableNow`) & `SeasonTabsSection`.
- **Home "Up Next"**: `DashboardStore::get_continue_watching` (`crates/engine/src/sqlite/dashboard.rs`) -> filters watchlist shows by `WatchlistEntry::is_up_next_ready()` (`WatchCategory::AvailableNow { in_progress: true }`) -> `GET /api/v1/dashboard` -> `HomeView` (`crates/frontend/src/pages/home.rs`).
- **Show Detail Hero**: `ShowDetailStore::get_show_detail` (`crates/engine/src/sqlite/details.rs`) -> populates `RichShowDetail.availability` -> `GET /api/v1/shows/:id` -> `HeroBanner` (`crates/frontend/src/pages/show_detail/hero.rs`, with `seasons::is_series_caught_up` treating completed ongoing `Returning Series` like *Citadel* `114922` as Caught Up).
- **Header Worker Telemetry**: `WorkerCoordinator` -> `WorkerStatus` in `GET /api/v1/status` -> `ambient_dot.rs` (`PipelineView`, `#worker-telemetry`).

### 2.6 Hyrum's Law Awareness & External Dependencies
- Existing callers expecting `ShowProgress` continue reading `entry.progress`, now sourced identically from `ShowAvailability.progress`.
- `ShowAvailability` fields on `WatchlistEntry` and `RichShowDetail` are `Option<ShowAvailability>` with `#[serde(default)]` for non-breaking deserialization across tests and fixtures.
- No new external crate dependencies added.

## 3. BDD SCENARIOS (RE-20)
- GIVEN *High Potential* (`226637`, S1–S2 watched, S3E1 `2027-01-05` on Disney+ UK) WHEN resolved THEN `category = AiringSoon { date: "2027-01-05" }`, `badge = Drops("2027-01-05")`, `is_caught_up = true`, `is_up_next_ready() == false`, and `next_uk_release` is `S3:E1` on `Disney+ UK`.
- GIVEN *Lioness* (`113962`, US/Paramount+, S1–S2 watched, S3 available) WHEN resolved THEN Step 6 (`DayAndDateSvod`) confirms S3 dates on `Paramount+`, `category = AvailableNow { in_progress: true }`, and `lacks_confirmed_uk_schedule = false`.
- GIVEN *Murdoch Mysteries* (`12786`, CA/CBC, `sky_tv` enabled, S1–S19 watched, S20 ongoing in CA without UK schedule) WHEN resolved THEN Step 8 yields `Unconfirmed` for S20E1, `category = AwaitingUkDate { in_progress: true }`, `badge = UkDateUnconfirmed`, `is_caught_up = true`, `lacks_confirmed_uk_schedule = true`, and `next_uk_release = None` (no fake Sky TV air banner).
- GIVEN *Ahsoka* (`114461`) or *The Rings of Power* (`84773`) with Season 0 specials and *Dept. Q* (`245703`) / *ONE PIECE* (`111110`) with post-dated `NULL`-date TBA stubs WHEN resolved THEN specials are ignored and watched dated shows enter `WatchCategory::CaughtUp`.
- GIVEN an unsubscribed show (`99001`) WHEN resolved THEN Step 2 or Step 4 yields `RegionalDate::NotOnYourServices` and places the card in the lowest active watchlist tier.

## 4. SUCCESS CRITERIA
- Single `ShowAvailabilityStore` trait and `ShowAvailabilityResolver::resolve` drive all backend responses and frontend views with zero duplicated availability logic.
- All unit tests, SQLite integration tests, live-DB audit across 378 shows in `~/.tellywatch/tellywatch.db`, `cargo fmt`, `cargo clippy`, `trunk build`, and Playwright E2E tests validate every scenario cleanly.
