# S0011: Next-Gen UI/UX, UK Air Date Integrity, Watchlist Search & Rich Media Hub

## 1. STATEMENT OF INTENT
- INTENT: Overhaul the TellyWatch user experience with open layout spacing, true UK regional air date disambiguation, dual-title local search indexing, episode still thumbnail rendering, automated trending provider resolution, dedicated new series premiere discovery, real-time watchlist search/filtering, modern season tabs with 16:9 episode cards, on-card 3-dot contextual action menus, and decommissioning of the dead discovery route.
- SCOPE: SQLite schema migrations (0021 through 0036), unified `tmdb_jobs` priority queue, DTO model extensions for origin metadata and episode stills/runtime, direct TMDB CDN delivery for episode stills, dual-title FTS5 search indexing (title + original_title), trending worker watch provider resolution, regional air date validation pure logic, `GET /api/v1/dashboard` premieres aggregation, Home dashboard layout overhaul, Watchlist search, filter bar, and on-card 3-dot action menu, Show Detail season tabs with 16:9 episode cards, and removal of legacy `#discover` fallback and `MainContainer`.
- GOAL: Eliminate visual clutter, resolve false UK air date reporting for international titles (e.g. Murdoch Mysteries), resolve missing trending shows by populating UK watch providers for weekly trending titles, enable sub-10ms dual-title local search for international titles, render 16:9 episode thumbnails via direct TMDB CDN URLs, replace bulky text buttons under cards with on-card 3-dot menus, and deliver a clean, modern media hub matching top streaming services.
- CLOSED LOOP (RE-79): User launches application -> observes open Home dashboard with living "New Series Premieres" and fully populated "Trending in UK" rows -> searches any show locally by either English or original language title in under 10ms -> clicks card to view Show Detail with verified UK dates and 16:9 season episodes with thumbnail stills -> toggles episode watch state -> navigates back to Home or Watchlist -> filters Watchlist via real-time search with instant visual feedback and manages actions via on-card 3-dot menu.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The system SHALL store and expose `origin_country` and `original_network` in show detail metadata.
- Ubiquitous: The system SHALL store both localized English title and `original_title` in the shows table and index both columns in the local FTS5 search index.
- Event-driven: WHEN schema migrations execute, the system SHALL enqueue unhydrated and delta-stale catalog shows into the persistent `tmdb_jobs` priority queue to backfill dual titles, origin metadata, and rich media assets.
- Ubiquitous: The system SHALL execute all catalog searches strictly against the local SQLite FTS5 index in under 10 milliseconds without issuing synchronous external network requests.
- Ubiquitous: The system SHALL store and expose `still_path` and `runtime` in episode records, and `poster_url` and `overview` in season summaries.
- Ubiquitous: The system SHALL resolve episode thumbnail `still_path` values directly to TMDB CDN URLs (`https://image.tmdb.org/t/p/w300/...`) for 16:9 episode cards.
- Event-driven: WHEN the weekly trending cache refreshes, the system SHALL fetch and persist UK watch providers for trending shows lacking local provider metadata, ensuring all trending shows matching user subscriptions are displayed.
- State-driven: WHILE a show has `origin_country != "GB"` and lacks a confirmed UK broadcast or web schedule entry, the system SHALL display its air date transparently with origin country attribution and label UK release as unconfirmed.
- Event-driven: WHEN release schedules are evaluated, the system SHALL exclude unverified foreign domestic broadcast dates from the Upcoming UK Drops feed.
- Event-driven: WHEN the dashboard is queried, the system SHALL aggregate upcoming brand-new series premieres where season number is 1 and episode number is 1 within a 14 to 30 day lookahead window.
- Ubiquitous: The system SHALL provide real-time, in-memory title search and multi-state filter pills on the Watchlist view.
- Ubiquitous: The system SHALL render secondary card actions inside a contextual 3-dot action menu on the card surface, eliminating text button bars beneath cards.
- Ubiquitous: The system SHALL render Show Detail seasons as selectable horizontal tabs and active season episodes as responsive 16:9 thumbnail cards with runtimes, synopsis snippets, and watch toggle buttons.
- Ubiquitous: The system SHALL route Show Detail back navigation directly to the Home dashboard and permanently remove the legacy `#discover` fallback and marketing splash container.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the database initializes, the system SHALL execute migration 0021 to add rich media, dual-title FTS5 columns, and regional origin metadata idempotently.
- Ubiquitous: The system SHALL provide persistent access via top-bar navigation to Home, Watchlist, Search, and Settings without orphaned or dead-end routes.
- State-driven: WHILE searching or filtering the Watchlist, the system SHALL update card visibility instantly without executing external network requests.
- Unwanted: IF show detail metadata or season information fails to load, the system SHALL display an actionable error message and provide a return button pointing to `#home`.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present the unified dashboard at the root `#home` route with open layout spacing and distinct section headers.
- State-driven: WHILE loading dashboard or watchlist feeds, the system SHALL display shimmering skeleton rows and cards preserving zero layout shift.
- State-driven: WHILE a watchlist search query yields no matches, the system SHALL display a clean empty state indicating no matching shows found with a reset button.
- Event-driven: WHEN an episode watch state is toggled in the episode card grid, the system SHALL render immediate optimistic checked state and propagate updated progress to the parent shell.
- Unwanted: IF an external API fails during background hydration, the system SHALL serve cached SQLite metadata and display a non-blocking ambient status dot.
- Ubiquitous: The system SHALL render the observable user interface conforming to the following wireframe layout specification:

```text
+------------------------------------------------------------------------------------+
| [Home]  [Watchlist (14)]       [Search TV Shows...]                    (.) [Settings]|
+------------------------------------------------------------------------------------+
|                                                                                    |
| Discover UK Television & On-Demand Drops                                           |
|                                                                                    |
| UP NEXT (Continue Watching) -----------------------------------------------------> |
| +--------------+  +--------------+  +--------------+                               |
| | [Poster Art] |  | [Poster Art] |  | [Poster Art] |                               |
| | Slow Horses  |  | Ludwig       |  | Blue Lights  |                               |
| | S3E4 Up Next |  | S1E2 Up Next |  | S2E1 Up Next |                               |
| +--------------+  +--------------+  +--------------+                               |
|                                                                                    |
| NEW SERIES PREMIERES (Next 30 Days) ---------------------------------------------> |
| +--------------+  +--------------+  +--------------+                               |
| | [Poster Art] |  | [Poster Art] |  | [Poster Art] |                               |
| | Dept. Q      |  | Riot Women   |  | King & Conqu.|                               |
| | S1 Drops 15N |  | S1 Drops 22N |  | S1 Drops 01D |                               |
| +--------------+  +--------------+  +--------------+                               |
|                                                                                    |
| TRENDING IN UK (Filtered by Subscriptions) --------------------------------------> |
| +--------------+  +--------------+  +--------------+  +--------------+             |
| | [Poster Art] |  | [Poster Art] |  | [Poster Art] |  | [Poster Art] |             |
| | Slow Horses  |  | The Penguin  |  | Rivals       |  | Agatha       |             |
| | Apple TV+    |  | Sky / NOW    |  | Disney+      |  | Disney+      |             |
| +--------------+  +--------------+  +--------------+  +--------------+             |
|                                                                                    |
| WATCHLIST VIEW:                                                                    |
| [Search Watchlist... ]   [All (14)] [In Progress (8)] [Airing Soon] [Completed]   |
| +--------------------------------------------------------------------------------+ |
| | +--------------+   +--------------+                                            | |
| | | [:]      [✓] |   | [:]      [✓] |    <-- [:] opens menu:                     | |
| | | [Poster Art] |   | [Poster Art] |        - Mark S1 Watched                   | |
| | | Slow Horses  |   | Ludwig       |        - Reset Watch Progress              | |
| | | S3E4 • 75%   |   | S1E2 • 33%   |                                            | |
| | +--------------+   +--------------+                                            | |
| +--------------------------------------------------------------------------------+ |
|                                                                                    |
| SHOW DETAIL VIEW (/shows/1234):                                                    |
| <- Back to Home                                                                    |
| [Backdrop Hero Image]                                                              |
| Murdoch Mysteries (2008) • 18 Seasons • [15] • Original Broadcast: Canada (CBC)    |
| Available on: [Sky TV / Alibi]                                                     |
| Note: Canada Season 18 ongoing (CBC) • UK Broadcast TBA                            |
|                                                                                    |
| Seasons: [ Season 1 ] [ Season 2 ] ... [ Season 18 (Active) ]                      |
| +--------------------------------------------------------------------------------+ |
| | +----------------+  The New Recruit (E1) • 45m • 7 Oct 2024 [✓ Watched]        | |
| | | 16:9 Thumbnail |  Detective Murdoch investigates a baffling case involving   | |
| | +----------------+  a high-profile official in Toronto...                      | |
| +--------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------+
```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User opens application and observes the open, unboxed Home dashboard with living rows including "New Series Premieres" and a full "Trending in UK" carousel matching enabled subscriptions.
2. Step 2 (Premiere Discovery): User browses the "New Series Premieres" row, clicks the bookmark icon on an upcoming S01E01 series, and observes it immediately reflected in the Watchlist counter.
3. Step 3 (Dual-Title Search): User types "Money Heist" into the search bar and observes instant local FTS5 matching, then navigates to the show detail.
4. Step 4 (Show Detail Inspection & Episode Stills): User reviews the show detail, clicks "Season 18" tab, reviews the responsive 16:9 episode cards with thumbnail stills and synopsis, and clicks the watch toggle on Episode 1.
5. Step 5 (Watchlist Actions & Search): User clicks "<- Back to Home" returning directly to `#home`, navigates to Watchlist, types a search query to filter shows in under 10ms, and clicks the 3-dot menu on a card to access secondary actions.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- Foreign show without UK schedule: GIVEN a show with origin country CA and no UK schedule entries WHEN show details are rendered THEN the system displays the origin broadcast date with a UK TBA disclaimer.
- UK domestic show air date: GIVEN a show with origin country GB WHEN show details are rendered THEN the system displays the air date as confirmed UK broadcast without foreign disclaimer.
- Trending show provider resolution: GIVEN a weekly trending show with no local provider IDs WHEN refresh_trending_cache executes THEN the worker queries UK watch providers, saves them to local storage, and includes the show in the trending carousel if matching enabled subscriptions.
- Dual-title search matching: GIVEN a show with title "Money Heist" and original_title "La Casa de Papel" WHEN user searches either title string THEN the system returns the show from local SQLite FTS5 in under 10 milliseconds.
- Episode still image rendering: GIVEN an episode with `still_path` WHEN the episode card is rendered THEN the frontend resolves the path directly to the TMDB CDN `w300` URL.
- Watchlist search with no matching query: GIVEN a populated watchlist WHEN user enters a search term matching zero titles THEN the system renders an empty state with a clear-search button.
- Card 3-dot action menu toggle: GIVEN a card on the Watchlist view WHEN user clicks the 3-dot icon THEN a floating context menu opens displaying secondary actions without triggering card navigation.
- Rapid season tab switching: GIVEN a show with multiple seasons WHEN user rapidly clicks between season tabs THEN the system switches the active episode grid without memory leaks or race conditions.
- Legacy discover route access: GIVEN a direct URL navigation to `#/discover` WHEN the application router parses the hash THEN the system redirects and normalizes the route to `#home`.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Foreign Drops): An episode whose show origin country is not GB and lacks a matching UK schedule row SHALL NEVER appear in the Upcoming UK Drops feed.
- P-2 (Local Search Bounds): All catalog searches and watchlist filtering SHALL complete in under 10 milliseconds strictly from local SQLite without synchronous external HTTP calls.
- P-3 (Orphan Route Absence): Navigating through any link or button in the application SHALL NOT trigger or mount `#discover` or `MainContainer`.
- P-4 (Direct CDN Artwork Delivery): Poster, backdrop, and episode still URLs SHALL resolve directly to TMDB CDN URLs without local binary disk cache overhead.
- P-5 (Trending Population Integrity): Trending in UK SHALL display all top trending shows whose resolved UK providers intersect with the user's active subscriptions, rather than dropping unhydrated titles.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Synchronous network calls during user search queries (violates local-first air gap).
- Non-Goal: Adding external third-party schedule APIs beyond TVMaze and TMDB.
- Non-Goal: Video streaming playback or unauthorized content hosting.
- Non-Goal: Multi-user cloud synchronization or remote server authentication.

### 4.2 Technical Constraints (RE-35)
- SQLite Schema: Must maintain backwards compatibility with existing database via additive migrations (`0021` through `0036`).
- Artwork Delivery: Posters, backdrops, and episode stills are served directly from the TMDB CDN without local disk caching.
- Performance: Must maintain sub-10ms local query latency and zero layout shift.

### 4.3 Architectural Rationale
- Selected Approach: Explicit dual-title FTS5 indexing (`title` + `original_title`) refreshed via unified `tmdb_jobs` priority queue worker pool, direct TMDB CDN delivery for artwork and stills, trending watch provider resolution, origin country classification, and modern Leptos CSR components.
- Alternatives Considered: Synchronous live API fallback during search (rejected because it destroys local-first performance, introduces UI spinners, and violates privacy); local disk image caching (retired in favor of direct TMDB CDN delivery to eliminate disk I/O and background image queue contention).
- Expected Consequences: Zero local disk image cache footprint and faster TMDB metadata/season hydration throughput.

## 5. TECHNICAL DEVIATIONS
- Local disk image caching (`ImageCacheStore`, `/api/v1/images/*`, `image_jobs`) and per-row status columns on `shows` were retired in migrations `0031`–`0035` in favor of direct TMDB CDN image delivery and the single unified `tmdb_jobs` priority queue.

## 6. SUCCESS CRITERIA
- 100% test pass rate across `cargo test` and zero Clippy warnings.
- Trending in UK displays a rich carousel of popular shows matching enabled subscriptions rather than a single isolated card.
- Dual-title search matches shows by either English or original language title strictly from local SQLite in <10ms.
- Episode thumbnail stills render in 16:9 episode cards via direct TMDB CDN URLs.
- Foreign air dates correctly distinguished from UK air dates with visible origin country attribution.
- Watchlist search filters items with zero latency and on-card 3-dot menus house secondary actions.
- Show Detail renders season tabs and 16:9 episode cards.
- Legacy `#discover` route and `MainContainer` completely decommissioned.
