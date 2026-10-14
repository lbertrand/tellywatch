# S0005: Watchlist & Pure Card Design ("Up Next" Progress Engine)

## 1. STATEMENT OF INTENT
- INTENT: Implement local-first watchlist management, season/episode progress tracking with an "Up Next" calculation engine, and establish the universal minimalist Pure Card Design across the entire application.
- SCOPE: `seasons`, `episodes`, `watchlist`, and `user_watch_history` SQLite tables, TMDB season/episode count hydration, `/api/v1/watchlist` and `/api/v1/watch/*` REST endpoints, Leptos `/watchlist` grid, "Up Next" progress calculation, and the universal `PureShowCard` component.
- GOAL: Allow users to track series, record episode progress, view their next unwatched episodes, and view clean visual poster cards with subtle provider micro-badges, free of button clutter, operating 100% offline.
- CLOSED LOOP (RE-79): User clicks a subtle watchlist toggle on a show -> Persist to `watchlist` in SQLite -> Calculate completion percentage and next unwatched episode -> Render updated pure poster card with sleek accent progress bar in <16ms.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL maintain `seasons`, `episodes`, `watchlist`, and `user_watch_history` tables in the local SQLite database.
- Ubiquitous: The system SHALL render show poster cards across all views using a standardized `PureShowCard` layout displaying: 2:3 poster artwork, a subtle top-left provider micro-badge, an optional single subtle hover action (`+` / `✓`), an ultra-thin bottom progress bar for in-progress series, show title, and dynamic episode context subtitle (`S{s}:E{e} • {title}` or season count).
- Ubiquitous: The `PureShowCard` component SHALL strictly omit broadcast air times, redundant free-to-air tags, and text button links ("Stream on...") from the card surface.
- Event-driven: WHEN an episode watch status is toggled, the engine SHALL recompute the next unwatched episode ("Up Next") and update completion percentage in local SQLite.
- Optional: WHERE a user marks an entire season watched, the engine SHALL update all child episode records in a single atomic transaction.
- State-driven: WHILE the application is offline, watch status toggling and "Up Next" recalculation SHALL execute 100% locally from SQLite in under 16ms without network dependency.
- Event-driven: WHEN a user unmarks an episode or resets progress on a series, the engine SHALL atomically remove the corresponding history records and recalculate progress.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN user navigates to `/watchlist` with zero tracked shows, the UI SHALL display a calm, guided empty state with an actionable "Find Shows" prompt.
- Ubiquitous: The system SHALL provide persistent access via the header `[Watchlist]` tab to inspect all tracked series, completion percentages, and next unwatched episodes.
- State-driven: WHILE watch status is updating over the network or local database, the UI SHALL apply optimistic state immediately (<16ms).
- Event-driven: WHEN viewing a tracked show, the UI SHALL provide a "Reset Progress" action to clear watch history and return the series to unstarted state.
- Unwanted: IF an API request fails, the UI SHALL rollback the optimistic update and display a subtle, non-blocking error toast.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability at the `/watchlist` route and via the universal `PureShowCard` across all views.
- State-driven: WHILE the watchlist is empty (Empty State), the system SHALL render a calm "Your Watchlist is Empty" state with a button to search or explore titles.
- State-driven: WHILE fetching watchlist data (Loading State), the system SHALL render shimmering skeleton poster cards.
- Event-driven: WHEN watchlist entries exist (Populated State), the system SHALL render a responsive grid of pure poster cards with subtle progress bars sorted by in-progress titles first.
- Unwanted: IF fetching fails, the system SHALL display an actionable error message with a "Retry" button.
  Optional Wireframe / Mock:
  ```text
  +-------------------------------------------------------------+
  |  Your Watchlist (3 Shows)                                   |
  |                                                             |
  |  +------------+   +------------+   +------------+           |
  |  |[Apple TV+] |   |[iPlayer]   |   |[Netflix]   |           |
  |  |   POSTER   |   |   POSTER   |   |   POSTER   |           |
  |  |            |   |            |   |            |           |
  |  | [======  ] |   | [========] |   |            |           |
  |  +------------+   +------------+   +------------+           |
  |  Slow Horses      Sherlock         Broadchurch              |
  |  S3:E2 • Games    Completed        3 Seasons                |
  +-------------------------------------------------------------+
  ```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots `warpstream` and navigates to `[Watchlist]`.
2. Step 2 (Navigation): User observes the initial empty watchlist state.
3. Step 3 (Initial Observation): User searches for "Slow Horses" via the header search and adds it.
4. Step 4 (Execution): User marks Season 1 watched on the show.
5. Step 5 (Final Observation): User navigates back to `[Watchlist]` and observes the pure card displaying provider micro-badge, "S2:E1 • ...", and accurate progress bar, free of button clutter.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Pure Card Layout & Provider Micro-Badge]: GIVEN any show rendered via `PureShowCard`, WHEN inspecting DOM, THEN a discrete top-left provider micro-badge SHALL be present and zero broadcast times or "Stream on..." text buttons SHALL exist on the card.
- [Atomic Season Mark]: GIVEN a season with 12 episodes, WHEN marked watched, THEN all 12 episodes SHALL update in SQLite atomically and progress bar reflect 100%.
- [Up Next Computation]: GIVEN S01E01 watched on an 8-episode season, WHEN computing progress, THEN "Up Next" SHALL recommend S01E02.
- [Offline Progress Mutation]: GIVEN network disconnected, WHEN user toggles episode watch state, THEN SQLite updates and progress bar recalculates locally in <16ms.
- [Reset Progress Lifecycle]: GIVEN a show with 5 watched episodes, WHEN user clicks "Reset Progress", THEN all watch history for that show SHALL be cleared and status return to Not Started.

### 3.2 Provable Properties (Invariants)
- P-1 (Progress Bounds): Calculated watch progress SHALL strictly satisfy `0.0 <= progress <= 100.0`.
- P-2 (Watch History Idempotency): No duplicate episode records SHALL exist in `user_watch_history`.
- P-3 (Local-First Offline Progress): All watch mutations and Up Next calculations SHALL execute against local SQLite without requiring external network connectivity.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party cloud sync (Trakt/TV Time cloud accounts).
- Non-Goal: Video playback or media file downloading.

### 4.2 Technical Constraints (RE-35)
- SQLite transactions for atomic batch watch updates.
- Leptos reactive signals for optimistic progress bar updates.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite progress tracking paired with pure, un-cluttered poster cards featuring subtle provider micro-badges and dynamic episode titles.
- Alternatives Considered: Retaining heavy multi-badge pills and button links on cards (discarded due to visual clutter and user fatigue).
- Expected Consequences: Full provider catalog and trailer playback move to the Show Detail page.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Clicking watch status updates progress bar in <16ms optimistically.
- Watchlist cards display pure artwork, subtle provider micro-badge, and dynamic episode title without button clutter.
- Episode tracking and Up Next math function completely offline.
- All quality gates pass cleanly.
