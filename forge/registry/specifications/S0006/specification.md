# S0006: Modern Show Detail Page & Media Hub

## 1. STATEMENT OF INTENT
- INTENT: Provide a comprehensive Show Detail page (`/shows/:id`) that centralizes rich series metadata, UK streaming deep links, BBFC maturity certification, embedded trailer playback, interactive "Add to Watchlist" toggling, and season/episode watch accordions, with graceful offline fallback and unified catalog progress.
- SCOPE: `show_videos` and `show_details` SQLite tables, `GET /api/v1/shows/:id` REST API endpoint, Leptos dynamic `#/shows/:id` route, hero backdrop header with watchlist button, trailer modal player, BBFC badge, season accordion with episode check-off, system browser deep link dispatch, unified catalog progress, and anti-flicker header indicator.
- GOAL: Centralize all rich metadata onto a dedicated detail hub, providing a complete closed-loop user journey from cold launch through search, watchlist addition, trailer playback, and episode tracking, while remaining viewable offline.
- CLOSED LOOP (RE-79): User on cold launch (with empty watchlist) searches or clicks any show card -> Navigates to `/shows/:id` -> Interactive "Add to Watchlist" toggle button atomically adds show to watchlist -> Render cinematic hero view with UK streaming links, BBFC rating, and interactive season accordion -> User can watch trailer, launch provider streams, or toggle individual episode watch states -> Watchlist view updates reactively with pure card progress.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL serve full show details including backdrop imagery, UK provider availability links, BBFC maturity certification, embedded trailer keys, and season/episode lists via `GET /api/v1/shows/:id`.
- Event-driven: WHEN a user clicks a poster card anywhere in the app, the UI SHALL navigate cleanly to `#/shows/:id`.
- Ubiquitous: The Show Detail view SHALL display a cinematic full-width backdrop hero with synopsis, UK streaming availability badges, official BBFC certification rating, an interactive "Add to Watchlist" / "In Watchlist" toggle button, and a "Watch Trailer" trigger.
- Ubiquitous: The search dropdown SHALL provide a quick-action watchlist toggle button allowing users to add titles directly from search results without navigating away.
- Event-driven: WHEN the user clicks "Watch Trailer", the UI SHALL open a privacy-enhanced YouTube embed player (`youtube-nocookie.com`) in an accessible modal.
- State-driven: WHILE interacting with the season accordion, the user SHALL be able to expand seasons and toggle individual episode watch states.
- Optional: WHERE a show lacks an official BBFC rating, the UI SHALL display a muted "Unrated" indicator without shifting layout.
- Event-driven: WHEN the user clicks a UK provider availability badge, the system SHALL dispatch the external streaming deep link to the desktop's system browser via `BrowserLauncher`.
- Ubiquitous: The system SHALL display catalog synchronization via a single unified progress indicator reaching 100% when all shows are resolved (including unavailable 404s), and display active daily delta updates via a non-regressing transient update badge without dropping the 100% baseline.
- State-driven: WHILE periodic health polls experience transient failure, the header status dot SHALL retain its connected state until three consecutive polls fail over ten seconds, preventing flickering.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN opening a show detail page for the first time with network access, the engine SHALL hydrate and cache full season, episode, and video metadata from TMDB into SQLite via a unified single request.
- State-driven: WHILE the user is offline, the Show Detail page SHALL render all cached data from local SQLite; for an unhydrated show, it SHALL render available local metadata with an offline notice.
- Ubiquitous: The system SHALL support deep linking directly to `#/shows/:id` with full browser back/forward history support.
- State-driven: WHILE show details are loading, the UI SHALL display shimmering skeleton placeholders for the hero and accordion.
- Unwanted: IF an invalid show ID is requested, the system SHALL render a clean 404 state with a "Back to Home" recovery button.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability at the `#/shows/:id` route.
- State-driven: WHILE show data is fetching (Loading State), the system SHALL render shimmering hero and accordion skeleton loaders.
- State-driven: WHILE a show has no trailer available, the "Watch Trailer" button SHALL be cleanly omitted without leaving empty space.
- Event-driven: WHEN metadata is loaded (Populated State), the system SHALL render the rich hero banner, provider stream links, BBFC badge, interactive watchlist toggle, and interactive season lists.
- State-driven: WHILE viewing an unhydrated show offline (Offline State), the system SHALL render title, overview, and poster with a banner stating "Detailed episode list pending internet connection".
- Unwanted: IF loading fails, the system SHALL display an actionable error banner with a retry button.
  Optional Wireframe / Mock:
  ```text
  +-------------------------------------------------------------+
  | [ HERO BACKDROP IMAGE ]                                     |
  | Slow Horses  [BBFC 15]  [+ Add to Watchlist]                |
  | [Watch on Apple TV+]  [▶ Trailer]                           |
  | "A dysfunctional team of MI5 agents..."                    |
  |                                                             |
  | ▼ Season 1 (6 Episodes)                                    |
  |   [✓] E1: Failure's Contagious (50m)                       |
  |   [ ] E2: Work Drinks (48m)                                |
  | ▶ Season 2 (6 Episodes)                                    |
  +-------------------------------------------------------------+
  ```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots the application with an empty watchlist.
2. Step 2 (Search & Add): User searches "Slow Horses" in header search dropdown, observes search results, and either clicks the quick-add button or clicks the card to navigate to `#/shows/:id`.
3. Step 3 (Detail Hero Observation): User observes route transition to `#/shows/:id` with skeleton loading resolving to full hero with `[+ Add to Watchlist]`, BBFC rating badge, and UK streaming links.
4. Step 4 (Execution & Interaction): User clicks "Add to Watchlist" (button transitions to `[In Watchlist]`), clicks "Watch Trailer" (verifying zero-telemetry `youtube-nocookie.com`), closes modal with Escape key, and checks off Season 1 Episode 1 as watched.
5. Step 5 (Watchlist Verification): User navigates to Watchlist view and observes the updated `PureShowCard` displaying 1/6 watched episodes (16.7%).

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Metadata Centralization]: GIVEN a show detail view, WHEN rendered, THEN official BBFC rating, UK provider stream links, and trailer player SHALL all be accessible on the page.
- [Detail Page Watchlist Toggle]: GIVEN an unwatchlisted show on `#/shows/:id`, WHEN user clicks "Add to Watchlist", THEN the show SHALL be atomically added to SQLite `watchlist` and button state updated to "In Watchlist".
- [Search Dropdown Quick Add]: GIVEN search results in the dropdown, WHEN user clicks the quick-add button, THEN the show SHALL be added to the watchlist without navigating away.
- [Modal Focus & Escape Cutoff]: GIVEN active trailer modal playing, WHEN user presses Escape, THEN modal SHALL close instantly and stop all audio playback.
- [Missing Metadata Fallback]: GIVEN a title with no trailer, WHEN detail view mounts, THEN the trailer button SHALL be cleanly hidden with zero layout shift.
- [Offline Show Detail Rendering]: GIVEN network disconnected and show previously cached, WHEN user opens `#/shows/:id`, THEN all seasons, episodes, and backdrop SHALL render from SQLite.
- [Provider Deep Link Dispatch]: GIVEN user clicks a provider badge, WHEN dispatched, THEN system browser SHALL launch with the provider's UK streaming URL.
- [Unified 100% Catalog Completion Math]: GIVEN catalog with 404 unavailable shows, WHEN progress is calculated, THEN both enriched and unavailable shows SHALL count toward 100% completion.
- [Non-Regressing Delta Progress]: GIVEN catalog at 100%, WHEN 24h delta flags shows for re-hydration, THEN catalog progress SHALL remain 100% and UI SHALL display an active update badge without dropping to 99%.
- [Anti-Flicker Header Hysteresis]: GIVEN transient network jitter during polling, WHEN a single poll drops, THEN the status indicator dot SHALL maintain its connected state and only turn red after three consecutive failures over 10 seconds.

### 3.2 Provable Properties (Invariants)
- P-1 (Deep Link Consistency): Direct navigation to `#/shows/:id` SHALL always load the exact show record identified by `:id`.
- P-2 (Trailer Privacy Invariant): All embedded video iframes SHALL strictly use `https://www.youtube-nocookie.com/embed/{key}`.
- P-3 (Offline Graceful Degradation): Opening a show detail page offline SHALL never throw an unhandled error or render a blank screen.
- P-4 (Non-Regressing Catalog Completion): Delta updates SHALL never decrement the catalog enrichment percentage below 100%.
- P-5 (Interactive Closed Loop Invariant): All watchlist and episode interactions on the detail view SHALL immediately update underlying local storage.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Floating bobble hover card expansion popups with edge collision detection (discarded for clean click-to-detail UX).
- Non-Goal: Full-screen video streaming inside WarpStream.

### 4.2 Technical Constraints (RE-35)
- TMDB API for video trailer keys and region `GB` BBFC certification.
- Leptos dynamic client-side route parameters.
- `BrowserLauncher` for external deep link handling.

### 4.3 Architectural Rationale
- Selected Approach: Dedicated, rich Show Detail page as the single media hub with interactive watchlist toggle and pure Playwright user journey.
- Alternatives Considered: Expanded hover cards on poster tiles (discarded due to visual clutter and jitter).
- Expected Consequences: Clean separation of high-density metadata from low-density browsing grids.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Show Detail page renders hero backdrop, interactive "Add to Watchlist" button, BBFC badge, UK provider links, next episode upcoming banner, and trailer player.
- Search dropdown offers quick-action watchlist addition.
- Poster clicks across the app navigate reliably to `#/shows/:id`.
- Cached shows render completely offline from SQLite.
- Catalog progress reaches and maintains 100% completion even with unavailable shows, with active updates displayed via a non-regressing transient badge.
- Pure Playwright E2E test verifies complete closed-loop user journey via UI interactions.
- All quality gates pass cleanly.
