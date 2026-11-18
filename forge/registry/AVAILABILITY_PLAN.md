# Plan: Unified UK Show Availability Resolver

*Status: PROPOSED (Ready for Implementation / S0012 Candidate)*

## 1. Problem

There are at least **5 separate implementations** of "what can the user watch, and when", and they disagree:

| Where | What it decides | File |
|---|---|---|
| `ShowRegionalAirDateContext::resolve_effective_air_date` | Per-episode UK date (cards and season list) | `crates/engine/src/sqlite/watchlist.rs` |
| `get_show_detail` next-episode block | Hero "Upcoming Episode" (separate foreign/provider rules) | `crates/engine/src/sqlite/details.rs` |
| `UpNextEngine` | Next unwatched episode and progress (includes season 0) | `crates/engine/src/pure/up_next.rs` |
| `classify_active_entry` / `PureShowCard` badge | Watchlist lane and the badge text | `crates/frontend/src/components/watchlist/types.rs`, `crates/frontend/src/components/card.rs` |
| `is_series_caught_up`, `compute_season_watch_status`, `lacks_confirmed_uk_schedule` | Detail "Caught Up" badge and disclaimer | `crates/frontend/src/pages/show_detail/seasons.rs`, `crates/frontend/src/pages/show_detail/hero.rs` |

### Root Causes Confirmed Against Local Database (`tellywatch.db`)

| Show | Observed Bug | Root Cause |
|---|---|---|
| **High Potential** (`226637`) | Card displays "Available Now" | Home "Up Next" row passes `upcoming_drop: None`, so `PureShowCard` shows "Available Now" for any episode that has a non-null date, including `S3E1` dated `2027-01-05` |
| **Lioness** (`113962`) | Card displays "UK Date Unconfirmed" | `Paramount+` is not treated as a day-and-date SVOD network. US origin + latest season + "not global SVOD" causes the effective UK air date to be wiped to `None`, even though `paramount_plus` is subscribed and the show is a Paramount+ original |
| **Murdoch Mysteries** (`12786`) | Card: "UK Date Unconfirmed". Detail: "next on Sky TV" | Card uses `ShowRegionalAirDateContext` (S20 has no UK schedule, so `None`, which is accurate). The detail page uses a separate rule (foreign show + any enabled provider trusts the CBC Canadian air date) and labels it with `provider_links.first()`, which is Sky TV |
| **Ahsoka, The Gilded Age, The Rings of Power, Dead City** | Wrong "next" episode | Season 0 specials are included in progress calculation, so `up_next` points to `S0E1` |
| **Dept. Q, ONE PIECE, Dune: Prophecy S2** | Sorted as "ready, in progress" | Future placeholder episodes with `air_date: None` are treated as watchable now by the watchlist lane classifier |
| **Lioness** on Detail page | Shows "Caught Up" | `is_series_caught_up` with `next_episode_to_air = None` treats any unstarted season as pending UK confirmation, even when it has already aired |

---

## 2. Confirmed Design Decisions

1. **What "today" means (`Europe/London`)**: Evaluated against the UK local calendar date (`Europe/London`, accounting for GMT/BST transitions) so late-evening UK broadcasts match the UK calendar day rather than drifting at 23:00–00:00 UTC.
2. **Back-catalogue rule for foreign shows on enabled UK services**: Prior completed seasons (`season_number < max_dated_season`, or all seasons of an `Ended`/`Canceled` series) of a foreign show carried by an enabled UK provider count as **`Confirmed(tmdb_date, BackCatalogue)` ("Available Now")**, while the latest season of an ongoing foreign non-SVOD series (e.g., *Murdoch Mysteries* S20 on CBC, *The Gilded Age* S4 on HBO) stays **`Unconfirmed`** unless a UK broadcast row exists in `schedule_items` or it airs on an enabled day-and-date SVOD service.
3. **Unstarted vs In-Progress priority ordering**: Keep distinct priority tiers in the active watchlist grid:
   1. `ReadyInProgress` (`AvailableNow { in_progress: true }`)
   2. `ReadyUnstarted` (`AvailableNow { in_progress: false }`)
   3. `AiringSoon` (ordered by soonest confirmed UK air date first)
   4. `CaughtUp` / `AwaitingUkDate`
   5. `NotOnYourServices`
   6. `Completed` (Ended/Canceled & 100% watched → collapsible archive)
4. **Shows not on enabled services (`NotOnYourServices`)**: Kept visible at the bottom of the active watchlist in their own lowest-priority tier with a clear badge (`Not on your services` / `UK Date Unconfirmed`).

---

## 3. Target Architecture: One Trait, One Pure Resolver, One Output Model

Every view in the application (Home rows, Watchlist cards/lanes/filters, Search/Catalog cards, Show Detail hero banner, and Season/Episode tabs) derives its state from a single `ShowAvailability` model produced by `ShowAvailabilityStore`:

```mermaid
flowchart LR
    subgraph Engine["crates/engine"]
        L["AvailabilityInputLoader<br/>(SQLite, batched)"] --> I["ShowAvailabilityInput<br/>(plain data)"]
        I --> R["ShowAvailabilityResolver<br/>(pure, no IO)"]
        R --> O["ShowAvailability<br/>(shared model)"]
    end
    O --> W["GET /api/v1/watchlist<br/>WatchlistEntry.availability"]
    O --> D["GET /api/v1/dashboard<br/>Up Next & Upcoming rows"]
    O --> S["GET /api/v1/shows/:id<br/>RichShowDetail.availability"]
    O --> E["GET /api/v1/shows/:id/seasons<br/>per-episode regional status"]
    W & D & S & E --> C["crates/frontend: render only<br/>(card badge, lane, hero, seasons)"]
```

### 3.1 The Trait (`crates/engine`)

```rust
#[async_trait]
pub trait ShowAvailabilityStore: Send + Sync {
    /// Full availability for one show (detail page, single card refresh after a watch toggle).
    async fn get_show_availability(&self, show_id: &str) -> Result<ShowAvailability, EngineError>;

    /// Batched: one query per table for N shows (watchlist and dashboard).
    /// Eliminates N+1 queries across 300+ watchlist shows.
    async fn get_show_availability_batch(
        &self,
        show_ids: &[String],
    ) -> Result<HashMap<String, ShowAvailability>, EngineError>;
}
```

The SQLite implementation only **loads facts**. All domain decisions live in a pure function:

```rust
pub struct ShowAvailabilityResolver;

impl ShowAvailabilityResolver {
    pub fn resolve(input: &ShowAvailabilityInput, uk_today: NaiveDate) -> ShowAvailability;
}
```

`uk_today` is injected, making every rule deterministically unit-testable without a database.

### 3.2 Input Model (Facts Only)

```rust
pub struct ShowAvailabilityInput {
    pub show_id: String,
    pub origin_country: Option<String>,
    pub original_network: Option<String>,
    pub status: Option<String>,                    // Returning Series / Ended / Canceled / In Production
    pub gb_providers: Vec<String>,                 // show_providers (TMDB GB watch/providers) + inferred
    pub enabled_subscriptions: HashSet<String>,
    pub episodes: Vec<EpisodeFact>,                // season > 0 only: (s, e, name, tmdb_air_date, watched)
    pub uk_schedule: Vec<ScheduleFact>,            // TVMaze UK rows: (s, e, date, time, provider_id, channel, accessible)
    pub tmdb_next_episode: Option<NextEpisodeAirInfo>,
}
```

### 3.3 Output Model (`crates/shared/src/models/availability.rs`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateSource {
    /// Confirmed from TVMaze UK broadcast/streaming schedule_items.
    UkSchedule,
    /// Domestic UK commission/broadcaster (GB origin or UK domestic network e.g. BBC One, ITV1, Channel 4, Sky).
    UkDomestic,
    /// Global simultaneous SVOD platform on an enabled subscription (Netflix, Apple TV+, Prime Video, Disney+, Paramount+, HBO Max).
    DayAndDateSvod,
    /// Prior season (or ended series) streaming in the back-catalogue of an enabled UK provider.
    BackCatalogue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionalDate {
    /// Confirmed UK release date on an enabled subscription.
    Confirmed {
        date: String,
        air_time: Option<String>,
        network_or_provider: Option<String>,
        source: DateSource,
    },
    /// Aired or scheduled in origin country, but no confirmed UK air date yet.
    Unconfirmed,
    /// Scheduled or streaming in the UK, but only on providers the user has not enabled.
    NotOnYourServices,
    /// Placeholder episode on TMDB with no air date anywhere (`air_date IS NULL`).
    Tba,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeAvailability {
    pub season_number: u32,
    pub episode_number: u32,
    pub title: String,
    pub regional_date: RegionalDate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchLane {
    /// Next unwatched episode has `RegionalDate::Confirmed` with `date <= uk_today`.
    AvailableNow { in_progress: bool },
    /// Next unwatched episode has `RegionalDate::Confirmed` with `date > uk_today`.
    AiringSoon { date: String },
    /// Next unwatched episode has `RegionalDate::Unconfirmed` (or unstarted `Tba`).
    AwaitingUkDate { in_progress: bool },
    /// Show is only on disabled UK providers or has no UK provider for a foreign show.
    NotOnYourServices { in_progress: bool },
    /// Ongoing series where all UK-available episodes are watched (and no future date is confirmed yet).
    CaughtUp,
    /// Ended or Canceled series where all episodes are watched (moves to Archive).
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AvailabilityBadge {
    AvailableNow,
    Drops(String),          // e.g. "2027-01-05" -> formatted as "Drops Tue, 5 Jan"
    UkDateUnconfirmed,
    NotOnYourServices,
    CaughtUp,
    Ended,
    None,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShowAvailability {
    pub show_id: String,
    pub lane: WatchLane,
    pub badge: AvailabilityBadge,
    pub is_caught_up: bool,
    pub lacks_confirmed_uk_schedule: bool,
    pub next_to_watch: Option<EpisodeAvailability>,
    pub next_uk_release: Option<NextEpisodeAirInfo>,
    pub watch_on: Vec<String>,
    pub progress: ShowProgress,
    pub episode_status: BTreeMap<(u32, u32), RegionalDate>,
}
```

---

## 4. Exact Resolution Rules (`ShowAvailabilityResolver::resolve`)

### 4.1 Preprocessing & Edge-Case Guards

1. **Season 0 Exclusion**:
   - Only regular episodes (`season_number > 0`) are loaded and evaluated. Specials (`season_number == 0`) never become `next_to_watch`, do not count toward watch progress percentages, and do not block `CaughtUp` / `Completed`.
2. **TBA Stub Handling**:
   - If a show has aired episodes (`has_any_dated_episodes == true`), unwatched placeholder stubs in future seasons with `tmdb_air_date == None` (like *Dept. Q* S2E1, *ONE PIECE* S3E1, *Dune: Prophecy* S2E1) are classified as `RegionalDate::Tba`.
   - When the user has watched all dated/aired episodes and the only remaining rows are `Tba` stubs, the user is **`CaughtUp`** (`100%` progress, `next_to_watch = None`, `badge = CaughtUp` on detail / no bogus `"UK Date Unconfirmed"` on the card).
3. **Provider Alias Normalization**:
   - `matches_subscription` handles canonical and database provider aliases (`paramount_plus` ↔ `paramount_plus_uk` ↔ `paramount`, `hbo_max` ↔ `max`, `sky_tv` ↔ `sky`, `channel5` ↔ `5` ↔ `my5`, etc.).

### 4.2 Per-Episode `RegionalDate` Decision Table

Evaluated in strict priority order for every regular episode (`season_number > 0`):

| Step | Condition | Result |
|---|---|---|
| **1** | A UK schedule row (`schedule_items`) exists on an **enabled** subscription for `(s, e)` | `Confirmed { date: schedule_date, air_time, network_or_provider, source: UkSchedule }` |
| **2** | A UK schedule row exists **only** on **disabled** subscriptions for `(s, e)` | `NotOnYourServices` |
| **3** | `tmdb_air_date` is `None` | `Tba` |
| **4** | Show has UK providers in `gb_providers` and **none** match `enabled_subscriptions` | `NotOnYourServices` |
| **5** | UK domestic show (`origin_country` is `GB`/`UK`/`None`, OR `original_network` is a UK domestic broadcaster: BBC, ITV/STV, Channel 4/E4/More4, Channel 5/5, Sky/U&Alibi/U&Dave) | `Confirmed { date: tmdb_date, source: UkDomestic }` |
| **6** | Foreign show, **day-and-date SVOD**: `has_enabled_uk_provider` AND (`original_network` maps to an enabled day-and-date platform OR `gb_providers` contains an enabled global SVOD: Netflix, Apple TV+, Prime Video, Disney+, Paramount+, HBO/Max via Sky/NOW) | `Confirmed { date: tmdb_date, source: DayAndDateSvod }` |
| **7** | Foreign show, **back-catalogue**: `has_enabled_uk_provider` AND (`season_number < max_dated_season` OR show `status` is `Ended`/`Canceled`) AND `tmdb_date <= uk_today` | `Confirmed { date: tmdb_date, source: BackCatalogue }` |
| **8** | Foreign show, latest/future season with no UK schedule evidence | `Unconfirmed` |

Rule 6 replaces partial/hard-coded SVOD checks so **Paramount+** (e.g., *Lioness*) and **HBO** (when on Sky/NOW) resolve consistently while **CBC** (e.g., *Murdoch Mysteries*) does not falsely trigger Sky TV release dates.

### 4.3 WatchLane, Progress & Hero Fields

```mermaid
flowchart TD
    A["Regular episodes only (season > 0)"] --> B{"Any non-TBA unwatched?"}
    B -- No --> C{"Status Ended/Canceled?"}
    C -- Yes --> Completed
    C -- No --> CU1["CaughtUp"]
    B -- Yes --> N["next = first unwatched (season ASC, ep ASC)"]
    N --> D{"RegionalDate of next"}
    D -- "Confirmed <= uk_today" --> E{"watched > 0?"}
    E -- Yes --> AN1["AvailableNow { in_progress: true }"]
    E -- No --> AN0["AvailableNow { in_progress: false }"]
    D -- "Confirmed > uk_today" --> AS["AiringSoon { date }"]
    D -- "Unconfirmed / Tba" --> AW["AwaitingUkDate { in_progress: watched > 0 }"]
    D -- NotOnYourServices --> NO["NotOnYourServices { in_progress: watched > 0 }"]
```

- **Progress denominator**: Counts **available UK episodes** (`Confirmed` with `date <= uk_today`, plus any episodes already marked watched), so 10 future episodes of an upcoming season never drop a caught-up show from `100%` to `50%`.
- **Caught Up (`is_caught_up`)**: `true` whenever `watched_episodes > 0`, all episodes with `Confirmed { date <= uk_today }` are watched, and the show is not `Ended`/`Canceled`.
- **Hero `next_uk_release`**: Earliest regular episode (`season > 0`) across `schedule_items`, `episodes`, or `tmdb_next_episode` whose resolved `RegionalDate` is `Confirmed { date, .. }` with `date >= uk_today`. Provider label uses `schedule_items.network_name` or the first **enabled** UK provider from `watch_on`. If `RegionalDate` is `Unconfirmed`, `NotOnYourServices`, or `Tba` (or a past boxset drop), `next_uk_release` is `None`.

### 4.4 Expected Results for Watchlist Examples

| Show | Origin / Network / UK Providers | Resolved `next_to_watch` | `lane` | Card Subtitle & Badge | Home "Up Next" Row? | Detail Page Hero |
|---|---|---|---|---|---|---|
| **High Potential** (`226637`) | `US` / `ABC` / `disney_plus_uk` (S1–S2 watched) | `S3:E1 • Garage Band` (`Confirmed 2027-01-05`) | `AiringSoon { date: "2027-01-05" }` | `S3:E1 • Garage Band`<br>**`Drops Tue, 5 Jan`** (100% bar) | **No** (not out until 5 Jan) | **`Caught Up`** + **`Upcoming Episode S3:E1 • Airs Tue, 5 Jan • Disney+ UK`** |
| **Lioness** (`113962`) | `US` / `Paramount+` / `paramount_plus` (S1–S2 watched) | `S3:E1 • The Spider and the Fly` (`Confirmed 2026-08-02`) | `AvailableNow { in_progress: true }` | `S3:E1 • The Spider and the Fly`<br>**`Available Now`** (66.7% bar) | **Yes** | Not Caught Up, no unconfirmed disclaimer, S3 dates shown |
| **Murdoch Mysteries** (`12786`) | `CA` / `CBC` / `sky_tv` (S1–S19 watched, S20 in CA) | `S20:E1 • The Maltese Falconer` (`Unconfirmed`) | `AwaitingUkDate { in_progress: true }` | `S20:E1 • The Maltese Falconer`<br>**`UK Date Unconfirmed`** (100% bar) | **No** | **`Caught Up`** + **`ℹ UK air date unconfirmed`** (No fake Sky TV banner) |
| **Return to Paradise** (`244978`) | `AU` / `BBC One` / `bbc_iplayer` (S1–S2 watched, S3 dropped Nov 6) | `S3:E1` (`Confirmed 2026-11-06`) | `AvailableNow { in_progress: true }` | `S3:E1`<br>**`Available Now`** (66.7% bar) | **Yes** | Not Caught Up, S3E1–E6 dated `2026-11-06` |
| **The Rings of Power** (`84773`) | `US` / `Prime Video` / `prime_video_uk` (S1–S2 watched, 36 S0 specials ignored) | `S3:E1` (`Confirmed 2026-11-11`) | `AvailableNow { in_progress: true }` | `S3:E1`<br>**`Available Now`** | **Yes** | **`Upcoming Episode S3:E5 • Airs Wed, 18 Nov • Prime Video UK`** |
| **Ahsoka** (`114461`) | `US` / `Disney+` / `disney_plus_uk` (S1 watched, 4 S0 specials ignored) | `S2:E1` (`Confirmed 2027-01-20`) | `AiringSoon { date: "2027-01-20" }` | `S2:E1 • Episode 1`<br>**`Drops Wed, 20 Jan`** (100% bar) | **No** | **`Caught Up`** + **`Upcoming Episode S2:E1 • Airs Wed, 20 Jan • Disney+ UK`** |
| **Dept. Q** (`245703`) & **ONE PIECE** (`111110`) | S1/S2 watched, next season has only `NULL`-date TBA stub | `None` (TBA stub ignored) | `CaughtUp` | No bogus unconfirmed badge (100% bar) | **No** | **`Caught Up`** |
| **The Gilded Age** (`81723`) | `US` / `HBO` / `sky_tv` (S1–S3 watched, S0 ignored, S4 no UK schedule) | `S4:E1 • Ring the Bells` (`Unconfirmed`) | `AwaitingUkDate { in_progress: true }` | `S4:E1 • Ring the Bells`<br>**`UK Date Unconfirmed`** (100% bar) | **No** | **`Caught Up`** + **`ℹ UK air date unconfirmed`** |

---

## 5. Consumers After the Change

| Consumer | Reads | Removed Duplicated Logic |
|---|---|---|
| Watchlist grid & grouping | `availability.lane` (sort: `AvailableNow { in_progress: true }` → `AvailableNow { in_progress: false }` → `AiringSoon` by date → `AwaitingUkDate` → `CaughtUp` → `NotOnYourServices`, then `Completed` archive) | `classify_active_entry`, `is_show_ended_and_completed` heuristics |
| Home "Up Next" row | `lane == AvailableNow { in_progress: true }` | `get_continue_watching` ad-hoc filter |
| Home "Upcoming Drops" | Stays schedule-driven, with candidate episodes using `RegionalDate::Confirmed` | Duplicate regional filter in `map_candidate_episode_row` |
| `PureShowCard` (all rows) | `availability.badge` and `availability.next_to_watch` | `upcoming_drop` prop guessing and `air_date.is_some()` → "Available Now" check |
| Detail hero | `availability.badge`, `availability.is_caught_up`, `availability.lacks_confirmed_uk_schedule`, `availability.next_uk_release`, `availability.watch_on` | `is_series_caught_up`, `lacks_confirmed_uk_schedule`, second resolver in `details.rs` |
| Seasons and episodes | `availability.episode_status[(s, e)]` (displays regional date or "UK date unconfirmed" per episode) | Per-episode date rewriting in `get_show_seasons` |
| Watch state toggles | Watch endpoints (`/api/v1/watch/*`) return recomputed `ShowAvailability` alongside/replacing `ShowProgress` | Client-side recomputation drift |

---

## 6. Implementation Phases

1. **Phase 1 — Shared Models & Pure Resolver**:
   - Create `crates/shared/src/models/availability.rs` (`DateSource`, `RegionalDate`, `EpisodeAvailability`, `WatchLane`, `AvailabilityBadge`, `ShowAvailability`) and update provider/network helpers in `crates/shared/src/models/mod.rs`.
   - Create `crates/engine/src/pure/availability.rs` (`ShowAvailabilityResolver::resolve` and pure `Europe/London` GMT/BST `uk_today` date helper).
   - Write comprehensive table-driven unit tests built from the fixtures in §4.4 plus boundary cases (season 0 exclusion, TBA stubs, GMT/BST day boundaries, ended & unwatched, schedule on disabled provider only).
2. **Phase 2 — `ShowAvailabilityStore` Trait & Batched SQLite Loader**:
   - Define `ShowAvailabilityStore` in `crates/engine/src/traits/` and implement `get_show_availability` + `get_show_availability_batch` on `SqliteEngine` and `MockStorageEngine`.
   - Wire `WatchlistStore::get_watchlist`, `WatchlistStore::get_show_progress`, `WatchlistStore::get_show_seasons`, `ShowDetailStore::get_show_detail`, and `DashboardStore::get_continue_watching` through `ShowAvailabilityStore`.
3. **Phase 3 — API Integration**:
   - Attach `availability: Option<ShowAvailability>` (or populated field) to `WatchlistEntry`, `RichShowDetail`, and watch-toggle responses so frontend transitions are clean and strictly typed.
4. **Phase 4 — Frontend Switch-Over**:
   - Update `PureShowCard`, `WatchlistCardItem`, `WatchlistView` (`types.rs`), `HomeView`, `HeroBanner`, and `SeasonTabsSection` to render directly from `availability`.
   - Remove obsolete duplicated helpers (`classify_active_entry`, `lacks_confirmed_uk_schedule`, `is_series_caught_up`, etc.) and replace with targeted component render tests per badge and lane.
5. **Phase 5 — Cleanup & Live Database Audit**:
   - Remove legacy regional resolution code from `crates/engine/src/sqlite/details.rs`, `ShowRegionalAirDateContext`, and redundant `UpNextEngine` call sites.
   - Run an audit script/test across all 378 shows in `~/.tellywatch/tellywatch.db` dumping `(show_id, title, next_to_watch, lane, badge)` to verify every watchlist show lands in the right category.
   - Run `cargo test --workspace`, `trunk build`, and `npx playwright test` (updating visual snapshots if needed).
