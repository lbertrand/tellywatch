# S0012: Unified UK Show Availability Resolver & Watch Category Engine

## 1. STATEMENT OF INTENT
- INTENT: Replace the 5 conflicting availability, regional air-date, watchlist classification, and detail hero calculations with a single authoritative Pure Core resolver (`ShowAvailabilityResolver::resolve`) backed by a single `ShowAvailabilityStore` trait and `ShowAvailability` DTO, while retiring all legacy `"lane"` terminology across worker telemetry, availability categories, and UI markup.
- SCOPE: Shared DTOs (`DateSource`, `RegionalDate`, `EpisodeAvailability`, `WatchCategory`, `AvailabilityBadge`, `ShowAvailability`), UK provider/network normalization and alias helpers (`crates/shared/src/models/mod.rs`), pure `Europe/London` GMT/BST date helper (`uk_today_from_epoch_secs`, `uk_today_date_string`), pure 8-step per-episode and show-level `ShowAvailabilityResolver` (`crates/engine/src/pure/availability.rs`), batched `ShowAvailabilityStore` trait & SQLite implementation (`crates/engine/src/sqlite/availability.rs`), mock engine support, integration across `WatchlistStore`, `ShowDetailStore`, and `DashboardStore`, frontend switch-over (`PureShowCard`, `WatchlistView`, `HomeView`, `HeroBanner`, `SeasonTabsSection`, `uk_local_epoch_seconds`), worker/UI terminology cleanup (`CycleOutcome::{Priority, Delta, BackgroundSweep}`, `WorkerStatus`/`workers`, `WorkerTelemetry`, `PipelineView`/`#worker-telemetry`/`.telemetry-pipeline*`), `ShowRegionalAirDateContext` removal, live SQLite database audit (`crates/engine/tests/availability_tests.rs`), and end-to-end Playwright verification (`tests/e2e/interactive/user_journey.spec.ts`).
- GOAL: Eliminate cross-view contradictions between Home "Up Next", Watchlist cards, Search cards, Show Detail hero banners, and Season episode lists; resolve all real-world show bugs (*High Potential*, *Lioness*, *Murdoch Mysteries*, *Return to Paradise*, *The Rings of Power*, *Ahsoka*, *Dept. Q*, *ONE PIECE*, *The Gilded Age*); enforce `Europe/London` local calendar dates; exclude Season 0 specials and post-dated TBA stubs from blocking caught-up state; isolate non-subscribed UK shows into `NotOnYourServices`; and purge all retired `"lane"` nomenclature.
- CLOSED LOOP (RE-79): User opens TellyWatch -> Home "Up Next" shows only `AvailableNow { in_progress: true }` shows -> Watchlist displays deterministic priority ordering (`AvailableNow { in_progress: true }` -> `AvailableNow { in_progress: false }` -> `AiringSoon` -> `AwaitingUkDate`/`CaughtUp` -> `NotOnYourServices` -> `Completed` archive) with instant `In Progress`/`Unstarted`/`Completed` filter pills -> Show Detail hero banner, Caught Up badge, UK unconfirmed notice, and Season/Episode regional dates match card badges identically -> toggling an episode updates progress, card badge, category, and hero countdown without reload drift.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities & Availability Computation Rules

#### A. Preprocessing & Invariant Guards
- Ubiquitous: **UK Local Calendar Date** — The system SHALL evaluate all calendar-date comparisons ("today") in `Europe/London` local time via `uk_today_from_epoch_secs` (accounting for British Summer Time transitions from `01:00 UTC` on the last Sunday of March to `01:00 UTC` on the last Sunday of October) in both engine resolution (`crates/engine/src/pure/availability.rs`) and frontend date countdown/formatting (`uk_local_epoch_seconds` in `crates/frontend/src/utils/date.rs`).
- Ubiquitous: **Season 0 Exclusion** — The system SHALL exclude specials (`season_number == 0`) when loading episodes/schedules for availability resolution, computing `next_to_watch`, calculating `watched_episodes` and `total_episodes`, determining `CaughtUp` / `Completed`, and executing `set_series_watched`.
- Ubiquitous: **Post-Dated TBA Stub Handling** — When a show has at least one dated episode (`max_dated_season.is_some()` or non-empty `uk_schedule`, i.e., `has_any_dated_episodes == true`), any unwatched episode with `tmdb_air_date == None` and no UK schedule row SHALL resolve to `RegionalDate::Tba` and SHALL be skipped when selecting `first_unwatched` and excluded from the `total_episodes` progress denominator so watched series do not drop below `100%` or show bogus `"UK Date Unconfirmed"` badges; when `!has_any_dated_episodes`, undated regular episodes SHALL retain `regular_episodes.len()` as `total_episodes` and select the first unwatched episode without raising a `"UK Date Unconfirmed"` warning badge (`AvailabilityBadge::None`, `lacks_confirmed_uk_schedule = false`), while unstarted non-ended series whose only regular episodes are `Tba` (with `has_any_dated_episodes == true` and `watched_episodes == 0`) SHALL surface `first_unwatched` as `unstarted_tba` in `WatchCategory::AwaitingUkDate { in_progress: false }`.
- Ubiquitous: **Provider Alias Normalization** — `matches_subscription` and `provider_id_aliases` SHALL treat canonical UK provider IDs and their aliases as equivalent: `now` <-> `now_tv`, `netflix` <-> `netflix_uk`, `prime_video` <-> `prime_video_uk` <-> `amazon_prime` <-> `amazon_prime_uk`, `disney_plus` <-> `disney_plus_uk`, `apple_tv` <-> `apple_tv_plus`, `paramount_plus` <-> `paramount_plus_uk` <-> `paramount`, `channel4` <-> `channel_4`, `channel5` <-> `channel_5` <-> `5` <-> `my5`, `sky` <-> `sky_tv`, `hbo_max` <-> `max`.
- Ubiquitous: **UK Domestic Network Classification** — `is_uk_domestic_network` SHALL recognize UK domestic broadcasters (`bbc*`, `itv*`, `stv`, `*channel 4*`, `e4`, `more4`, `*channel 5*`, `5`, `my5`, `sky*`, `*u&alibi*`, `alibi`, `*u&dave*`, `dave`, `now`, `now tv`) while explicitly rejecting non-UK networks containing `america`, `canada`, or `australia` (such as `BBC America`).
- Ubiquitous: **Global Day-and-Date SVOD Inference** — `is_global_svod_network`, `is_global_svod_provider`, and `infer_uk_provider_from_network` SHALL recognize Netflix, Apple TV+, Prime Video/Amazon, Disney+, Paramount+, and HBO Max/Max as global simultaneous day-and-date SVOD platforms regardless of `origin_country`, and infer UK domestic provider IDs from UK domestic networks when `origin_country` is `GB`/`UK` or `is_uk_domestic_network` holds.
- Ubiquitous: **Provider Merging & Watch Ordering** — `effective_gb_providers` SHALL merge TMDB `gb_providers` with providers inferred from `original_network` segments deduplicated by canonical provider key, and `watch_on` SHALL collect all enabled UK providers ordered by `canonical_display_priority` and formatted via `canonical_provider_display_name`.

#### B. 8-Step Per-Episode `RegionalDate` Decision Table
- Ubiquitous: For every regular episode (`season_number > 0`), `ShowAvailabilityResolver` SHALL evaluate `RegionalDate` in the strict 8-step priority order defined below:

| Step | Condition | Resulting `RegionalDate` |
|---|---|---|
| **1** | `schedule_items` contains a row for `(s, e)` on an **enabled** subscription (`is_enabled == true`) with a valid ISO date | `Confirmed { date: schedule_date, air_time, network_or_provider, source: UkSchedule }` (preferring `network_name`, falling back to canonical provider display name) |
| **2** | `schedule_items` contains rows for `(s, e)` and none are enabled | `NotOnYourServices` |
| **3** | Normalized `tmdb_air_date` is `None` | `Tba` |
| **4** | `!effective_gb_providers.is_empty()` AND `!has_enabled_uk_provider` | `NotOnYourServices` |
| **5** | `is_uk_origin_country(origin_country)` (`GB`, `UK`, or `None`/empty) OR any `original_network` segment passes `is_uk_domestic_network` | `Confirmed { date: tmdb_date, air_time: None, network_or_provider: watch_on.first().cloned(), source: UkDomestic }` |
| **6** | `has_enabled_uk_provider` AND (`original_network` maps via `is_global_svod_network` + `infer_uk_provider_from_network` to an enabled subscription OR `watch_on` contains a provider passing `is_global_svod_provider`) | `Confirmed { date: tmdb_date, air_time: None, network_or_provider: Some(day_and_date_provider_label), source: DayAndDateSvod }` |
| **7** | `has_enabled_uk_provider` AND (`season_number < max_dated_season` OR `is_show_ended_or_canceled(status)`) AND `tmdb_date <= uk_today` | `Confirmed { date: tmdb_date, air_time: None, network_or_provider: watch_on.first().cloned(), source: BackCatalogue }` |
| **8** | Foreign ongoing latest/future season with no confirmed UK schedule evidence | `Unconfirmed` |

- Ubiquitous: Foreign non-SVOD shows on broadcasters such as HBO or CBC (including *Murdoch Mysteries* S20 and *The Gilded Age* S4 on Sky/NOW) SHALL fall through Step 6 into Step 7 (`BackCatalogue`) for prior seasons and Step 8 (`Unconfirmed`) for the latest ongoing season unless a confirmed `schedule_items` row exists in Step 1.

#### C. Show-Level `WatchCategory`, `AvailabilityBadge`, Progress & Hero Rules
- Ubiquitous: **Next Episode Selection** — `selected_next` SHALL be the earliest unwatched regular episode (`(season_number, episode_number)` ascending) excluding `RegionalDate::Tba` when `has_any_dated_episodes == true`, or falling back to `unstarted_tba` if all regular episodes are unwatched `Tba` stubs in a non-ended show.
- State-driven: WHILE `selected_next` is `None` and the show status is `Ended` or `Canceled`, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::Completed`, `badge = AvailabilityBadge::Ended`, `is_caught_up = false`, and `lacks_confirmed_uk_schedule = false`.
- State-driven: WHILE `selected_next` is `None`, the show is not ended, and `regular_episodes` is empty, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::AwaitingUkDate { in_progress: false }`, `badge = AvailabilityBadge::None`, `is_caught_up = false`, and `lacks_confirmed_uk_schedule = false`.
- State-driven: WHILE `selected_next` is `None`, the show is not ended, and `regular_episodes` is non-empty, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::CaughtUp`, `badge = AvailabilityBadge::CaughtUp`, `is_caught_up = true`, and `lacks_confirmed_uk_schedule = false`.
- State-driven: WHILE `selected_next` resolves to `RegionalDate::Confirmed { date, .. }` with `date <= uk_today`, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::AvailableNow { in_progress }`, `badge = AvailabilityBadge::AvailableNow`, `is_caught_up = false`, and `lacks_confirmed_uk_schedule = false` (where `in_progress = watched_episodes > 0`).
- State-driven: WHILE `selected_next` resolves to `RegionalDate::Confirmed { date, .. }` with `date > uk_today`, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::AiringSoon { date }`, `badge = AvailabilityBadge::Drops(date)`, `is_caught_up = caught_up_so_far`, and `lacks_confirmed_uk_schedule = false` (where `caught_up_so_far = in_progress && all_available_confirmed_watched && !is_ended_or_canceled`).
- State-driven: WHILE `selected_next` resolves to `RegionalDate::Unconfirmed` or `RegionalDate::Tba` and `has_any_dated_episodes == false`, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::AwaitingUkDate { in_progress }`, `badge = AvailabilityBadge::None`, `is_caught_up = caught_up_so_far`, and `lacks_confirmed_uk_schedule = false`.
- State-driven: WHILE `selected_next` resolves to `RegionalDate::Unconfirmed` or `RegionalDate::Tba` and `has_any_dated_episodes == true`, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::AwaitingUkDate { in_progress }`, `badge = AvailabilityBadge::UkDateUnconfirmed`, `is_caught_up = caught_up_so_far`, and `lacks_confirmed_uk_schedule = true`.
- State-driven: WHILE `selected_next` resolves to `RegionalDate::NotOnYourServices`, `ShowAvailabilityResolver` SHALL set `category = WatchCategory::NotOnYourServices { in_progress }`, `badge = AvailabilityBadge::NotOnYourServices`, `is_caught_up = caught_up_so_far`, and `lacks_confirmed_uk_schedule = false`.
- Ubiquitous: **Progress Denominator** — When `has_any_dated_episodes == true`, `total_episodes` SHALL count only regular episodes that are either `watched == true` OR have `RegionalDate::Confirmed { date, .. }` with `date <= uk_today`, computing `percentage` as `min((watched_episodes / total_episodes) * 100.0, 100.0)` and `is_completed = total_episodes > 0 && watched_episodes >= total_episodes`.
- Ubiquitous: **Hero `next_uk_release`** — `resolve_next_uk_release` SHALL select the earliest episode across `regular_episodes`, enabled `uk_schedule` rows (`season > 0`), and `tmdb_next_episode` (`season > 0`) whose resolved `RegionalDate` is `Confirmed { date, .. }` with `date >= uk_today` (sorted by `(air_date, season_number, episode_number)`), inheriting `air_time` or `network_name` from the latest enabled (or UK domestic) linear `uk_schedule` row on that show when absent or falling back to `watch_on.first()`, while ensuring Unconfirmed, `NotOnYourServices`, `Tba`, and past episodes SHALL NOT populate `next_uk_release`.

#### D. Terminology Alignment (Retirement of Legacy "Lane" Nomenclature)
- Ubiquitous: All availability, worker, API, CSS, and test identifiers SHALL avoid legacy `"lane"` terminology in favor of `WatchCategory` / `category` / `data-category` (availability) and `CycleOutcome::{Priority, Delta, BackgroundSweep}`, `WorkerStatus`, `workers`, `WorkerTelemetry`, `PipelineView`, `compute_stage_views`, `#worker-telemetry`, and `.telemetry-pipeline*` (worker orchestration & header telemetry).

### 2.2 Operational Lifecycle (RE-80)
- Ubiquitous: `SqliteEngine` SHALL expose `ShowAvailabilityStore` with single-show `get_show_availability` and 200-ID chunked batched `get_show_availability_batch` (eliminating N+1 SQLite queries across 378+ watchlist shows).
- Ubiquitous: `WatchlistStore::get_watchlist`, `WatchlistStore::get_show_progress`, `WatchlistStore::get_show_seasons`, `ShowDetailStore::get_show_detail`, and `DashboardStore::get_continue_watching` SHALL all derive availability, badges, progress, `next_uk_release`, and per-episode `regional_date` from `ShowAvailabilityStore` / `ShowAvailabilityResolver`.
- Event-driven: WHEN a user navigates to Watchlist or Home or Show Detail, every component SHALL read directly from `ShowAvailability` (`category`, `badge`, `is_caught_up`, `lacks_confirmed_uk_schedule`, `next_to_watch`, `next_uk_release`, `watch_on`, `progress`, `episode_status`) rather than re-running ad-hoc heuristics.

### 2.3 Observable Presentation & Real-World Show Matrix (RE-79, RE-81)
- Ubiquitous: Active watchlist entries SHALL partition completed `Ended`/`Canceled` shows (`WatchCategory::Completed`) into the collapsible `"Ended & Completed"` archive and ongoing caught-up shows without a confirmed UK drop date (`WatchCategory::CaughtUp`, or `AwaitingUkDate` with `is_caught_up == true`) into a collapsible `"Caught Up"` section directly above it (collapsed by default and auto-expanded when searching or selecting the `Completed` filter pill), while sorting remaining active shows by strict priority tier (`ReadyInProgress` -> `ReadyUnstarted` -> `AiringSoon` soonest first -> unstarted `AwaitingUkDate` -> `NotOnYourServices`), breaking ties within non-AiringSoon tiers by in-progress (`watched_episodes > 0`) then A–Z title.
- Ubiquitous: Home "Up Next" (`get_continue_watching`) SHALL include only watchlist shows whose resolved `WatchCategory` is `AvailableNow { in_progress: true }` (i.e., `is_up_next_ready()`).
- Ubiquitous: Show Detail `is_series_caught_up` SHALL treat ongoing `Returning Series` whose existing regular seasons are 100% watched with `next_episode_to_air == None` (such as *Citadel* `114922`) as `"Caught Up"` identically to `ShowAvailability.is_caught_up`.
- Ubiquitous: All real-world regression shows SHALL render consistently across Card, Home, Watchlist, and Detail Hero:

| Show | Origin / Network / UK Providers | Resolved `next_to_watch` | `WatchCategory` | Card Badge | Home "Up Next"? | Detail Hero |
|---|---|---|---|---|---|---|
| **High Potential** (`226637`) | `US` / `ABC` / `disney_plus_uk` (S1–S2 watched) | `S3:E1` (`Confirmed 2027-01-05`) | `AiringSoon { date: "2027-01-05" }` | `Drops Tue, 5 Jan` (100%) | No | `Caught Up` + `Upcoming Episode S3:E1 • Disney+ UK` |
| **Lioness** (`113962`) | `US` / `Paramount+` / `paramount_plus` (S1–S2 watched) | `S3:E1` (`Confirmed`, `DayAndDateSvod`) | `AvailableNow { in_progress: true }` | `Available Now` (66.7%) | Yes | Not Caught Up, no unconfirmed disclaimer |
| **Citadel** (`114922`) | `US` / `Prime Video` / `prime_video_uk` (S1–S2 watched, no S3 dates yet) | `None` | `CaughtUp` | Collapsible `Caught Up` bar (100%) | No | `Caught Up`, no unconfirmed disclaimer |
| **Murdoch Mysteries** (`12786`) | `CA` / `CBC` / `sky_tv` (S1–S19 watched, S20 ongoing CA) | `S20:E1` (`Unconfirmed`) | `AwaitingUkDate { in_progress: true }` | `UK Date Unconfirmed` (Collapsible `Caught Up` bar) | No | `Caught Up` + UK unconfirmed notice (no fake Sky banner) |
| **Return to Paradise** (`244978`) | `AU` / `BBC One` / `bbc_iplayer` (S1–S2 watched) | `S3:E1` (`Confirmed`, `UkDomestic`) | `AvailableNow { in_progress: true }` | `Available Now` | Yes | Not Caught Up, S3 UK dates confirmed |
| **The Rings of Power** (`84773`) | `US` / `Prime Video` / `prime_video_uk` (S0 ignored) | `S3:E1` (`Confirmed`, `DayAndDateSvod`) | `AvailableNow { in_progress: true }` | `Available Now` | Yes | `Upcoming Episode S3:E5 • Airs ... • Prime Video UK` |
| **Ahsoka** (`114461`) | `US` / `Disney+` / `disney_plus_uk` (S1 watched, S0 ignored) | `S2:E1` (`Confirmed 2027-01-20`) | `AiringSoon { date: "2027-01-20" }` | `Drops Wed, 20 Jan` (100%) | No | `Caught Up` + `Upcoming Episode S2:E1 • Disney+ UK` |
| **Dept. Q** (`245703`) & **ONE PIECE** (`111110`) | Dated prior seasons watched + future `NULL`-date TBA stub | `None` (TBA stub skipped) | `CaughtUp` | Collapsible `Caught Up` bar (100%) | No | `Caught Up`, no bogus unconfirmed disclaimer |
| **The Gilded Age** (`81723`) | `US` / `HBO` / `sky_tv` (S1–S3 watched, S0 ignored) | `S4:E1` (`Unconfirmed`) | `AwaitingUkDate { in_progress: true }` | `UK Date Unconfirmed` (Collapsible `Caught Up` bar) | No | `Caught Up` + UK unconfirmed notice |

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Seed database with all §2.3 shows plus unstarted back-catalogue (`20101`), disabled-provider show (`99001`), and ended 100%-watched archive show (`1396`).
2. Verify Home "Up Next" includes only `AvailableNow { in_progress: true }` shows (*Lioness*, *Return to Paradise*, *The Rings of Power*).
3. Verify Watchlist active grid renders priority tiers in order, partitions `Completed` into the collapsible archive, shows `Not on your services` for `99001`, and renders `Drops ...` for future `AiringSoon` shows.
4. Click `In Progress`, `Unstarted`, and `Completed` filter pills to confirm instant category-aligned filtering.
5. Open *High Potential* (`226637`) and *Murdoch Mysteries* (`12786`) Detail pages to verify `Caught Up` badge parity, countdown banner vs UK unconfirmed notice, Season 0 absence, and episode toggle state synchronization.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- **Europe/London BST vs GMT boundary**: GIVEN an epoch timestamp at `23:30 UTC` in July (BST, `00:30` next day in London) vs `23:30 UTC` in January (GMT, `23:30` same day in London) WHEN `uk_today_from_epoch_secs` runs THEN it returns the exact `Europe/London` local calendar date.
- **Season 0 specials excluded**: GIVEN a show with 36 specials in Season 0 and watched Seasons 1–2 WHEN resolved THEN Season 0 episodes never appear in `next_to_watch`, `progress.total_episodes`, or `episode_status`.
- **BBC America guard**: GIVEN a US show on `"BBC America"` without `GB` origin or UK schedule WHEN `is_uk_domestic_network` runs THEN it returns `false` and does not treat US air dates as UK domestic releases.
- **Paramount+ and HBO Max SVOD matching**: GIVEN a US Paramount+ show (`113962`) with `paramount_plus` subscribed WHEN resolved THEN Step 6 yields `Confirmed { source: DayAndDateSvod }` even before TVMaze schedule rows exist.
- **Prior seasons vs latest ongoing foreign non-SVOD season**: GIVEN *Murdoch Mysteries* (`CA`/`CBC`) carried on subscribed `sky_tv` with S1–S19 aired in the past and S20 airing on CBC without UK schedule WHEN S1–S19 are unwatched THEN S1E1 is `Confirmed { source: BackCatalogue }`; WHEN S1–S19 are watched THEN S20E1 is `Unconfirmed` (`AwaitingUkDate`, `is_caught_up = true`).
- **Disabled-provider show**: GIVEN a show with UK schedule rows or `gb_providers` exclusively on disabled services WHEN resolved THEN `category = NotOnYourServices`, `badge = NotOnYourServices`, and `next_uk_release = None`.

### 3.2 Provable Properties (Invariants)
- **P-1 (Single Source of Truth)**: All availability fields on `WatchlistEntry`, `RichShowDetail`, `EpisodeDetail`, `PureShowCard`, `WatchlistView`, `HomeView`, `HeroBanner`, and `SeasonTabsSection` originate from `ShowAvailabilityResolver::resolve`.
- **P-2 (No Season 0 Leakage)**: For every `ShowAvailability` produced by `ShowAvailabilityStore`, zero keys in `episode_status` have `season_number == 0`, and `next_to_watch` / `next_uk_release` never reference `season_number == 0`.
- **P-3 (Zero Foreign Drops in Upcoming/UpNext)**: `next_uk_release` is `None` unless a regular episode has `RegionalDate::Confirmed { date >= uk_today, .. }`, and `get_continue_watching` contains only `WatchCategory::AvailableNow { in_progress: true }`.
- **P-4 (Zero Future Inflation of Progress)**: Future confirmed episodes (`date > uk_today`), `Unconfirmed` future-season episodes, and post-dated `Tba` stubs never lower a show's watched percentage below `100%` when all UK-available episodes are watched.
- **P-5 (Zero Legacy Lane Identifiers)**: `crates/`, `tests/`, and `forge/registry/specifications/S0012/` contain zero legacy `"lane"` availability or worker terminology.
- **P-6 (Live DB Scalability & Integrity)**: `get_show_availability_batch` resolves all shows in `~/.tellywatch/tellywatch.db` in 200-ID chunks with consistent `category`/`badge`/`next_to_watch` output and zero panics.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Adding new external schedule providers beyond TMDB and TVMaze.
- Non-Goal: Multi-region timezone selection outside UK (`Europe/London`).
- Non-Goal: Modifying the user's live `~/.tellywatch/tellywatch.db` during automated tests (live audit copies to an isolated `TempDir`).

### 4.2 Technical Constraints (RE-35)
- Pure Core / Effectful Shell separation: `crates/engine/src/pure/availability.rs` performs zero I/O and zero system clock reads inside `ShowAvailabilityResolver::resolve` (`uk_today` is injected).
- Backwards-compatible SQLite migrations and serde compatibility (`episode_status` serialized with `"season:episode"` string keys via `episode_status_serde`).
- Maximum batch bind parameters avoided by chunking SQLite `IN (...)` clauses to 200 show IDs.

### 4.3 Architectural Rationale
- Selected Approach: Centralize all regional date, watch progress, badge, category, and hero release logic inside one pure function `ShowAvailabilityResolver::resolve` fed by one batched trait `ShowAvailabilityStore`.
- Alternatives Considered: Patching the 5 disparate call sites independently (rejected because card badges, watchlist ordering, home "Up Next", and hero "Upcoming Episode" immediately drift out of sync whenever edge cases like Season 0, TBA stubs, or Paramount+ are adjusted).

## 5. TECHNICAL DEVIATIONS
- Superseded and retired the exploratory `forge/registry/AVAILABILITY_PLAN.md` document upon promoting its design, rules, and completed verification evidence into `S0012`.
- Removed `ShowRegionalAirDateContext` (`crates/engine/src/pure/regional_air_date.rs` replacement & legacy ad-hoc context) and consolidated provider matching on shared helpers in `crates/shared/src/models/mod.rs`.

## 6. SUCCESS CRITERIA
- All workspace formatting and static analysis checks pass with zero warnings (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p frontend --target wasm32-unknown-unknown -- -D warnings`).
- Pure unit tests (`crates/engine/src/pure/availability.rs`), SQLite integration tests + isolated live DB audit (`crates/engine/tests/availability_tests.rs`), backend tests, frontend tests, WASM `trunk build`, and Playwright E2E walkthrough (`tests/e2e/interactive/user_journey.spec.ts`) cover every §2.3 scenario and invariant.
- Zero legacy `"lane"` references remain in source, tests, CSS, or `S0012` specification artifacts.
