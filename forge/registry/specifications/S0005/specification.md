# S0005: Watchlist & Pure Card Design ("Up Next" Progress Engine)

## 1. STATEMENT OF INTENT
- INTENT: Implement watchlist management and episode tracking with an "Up Next" calculation engine, while establishing a minimalist Pure Card Design across the entire application.
- SCOPE: `watchlist` and `user_watch_history` SQLite tables, `/api/v1/watchlist` and `/api/v1/watch/*` REST endpoints, Leptos `/watchlist` grid, "Up Next" progress calculation, and the universal `PureShowCard` component.
- GOAL: Allow users to track series, record episode progress, view their next unwatched episodes, and view clean visual poster cards free of colored badge clutter.
- CLOSED LOOP (RE-79): User clicks a subtle watchlist toggle on a show -> Persist to `watchlist` in SQLite -> Calculate completion percentage and next unwatched episode -> Render updated pure poster card with sleek accent progress bar in <16ms.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL store tracked show records in `watchlist` and episode timestamps in `user_watch_history`.
- Ubiquitous: The system SHALL render show poster cards across all views using a standardized `PureShowCard` layout displaying exclusively: 2:3 poster artwork, title, an optional single subtle hover action (`+` / `✓`), and an ultra-thin bottom progress bar for in-progress series.
- Ubiquitous: The `PureShowCard` component SHALL strictly omit colored provider pills, free-to-air tags, broadcast air times, and explicit text button links from the card surface.
- Event-driven: WHEN an episode watch status is toggled, the engine SHALL recompute the next unwatched episode ("Up Next") and update completion percentage.
- Optional: WHERE a user marks an entire season watched, the engine SHALL update all child episode records in a single atomic transaction.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN user navigates to `/watchlist` with zero tracked shows, the UI SHALL display a calm, guided empty state with an actionable "Find Shows" prompt.
- Ubiquitous: The system SHALL provide persistent access via the header `[Watchlist]` tab to inspect all tracked series and completion stats.
- State-driven: WHILE watch status is updating over the network, the UI SHALL apply optimistic state immediately (<16ms).
- Unwanted: IF an API request fails, the UI SHALL rollback the optimistic update and display a subtle, non-blocking error toast.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability at the `/watchlist` route and via the universal `PureShowCard` across all views.
- State-driven: WHILE the watchlist is empty (Empty State), the system SHALL render a calm "Your Watchlist is Empty" state with a button to search or explore titles.
- State-driven: WHILE fetching watchlist data (Loading State), the system SHALL render shimmering skeleton poster cards.
- Event-driven: WHEN watchlist entries exist (Populated State), the system SHALL render a responsive grid of pure poster cards with subtle progress bars.
- Unwanted: IF fetching fails, the system SHALL display an actionable error message with a "Retry" button.
  Optional Wireframe / Mock:
  ```text
  +-------------------------------------------------------------+
  |  Your Watchlist (3 Shows)                                   |
  |                                                             |
  |  +------------+   +------------+   +------------+           |
  |  |            |   |            |   |            |           |
  |  |   POSTER   |   |   POSTER   |   |   POSTER   |           |
  |  |            |   |            |   |            |           |
  |  | [======  ] |   | [========] |   |            |           |
  |  +------------+   +------------+   +------------+           |
  |  Slow Horses      Sherlock         Broadchurch              |
  |  S3 E2 Next       Completed        Not Started              |
  +-------------------------------------------------------------+
  ```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots `warpstream` and navigates to `[Watchlist]`.
2. Step 2 (Navigation): User observes the initial empty watchlist state.
3. Step 3 (Initial Observation): User searches for "Slow Horses" via the header search and adds it.
4. Step 4 (Execution): User marks Season 1 watched on the show.
5. Step 5 (Final Observation): User navigates back to `[Watchlist]` and observes the pure card displaying "S2 E1 Next" with an accurate progress bar, free of badge or button clutter.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Pure Card Clutter Elimination]: GIVEN any show rendered via `PureShowCard`, WHEN inspecting DOM, THEN zero provider badges, broadcast times, or "Stream on..." text buttons SHALL exist on the card.
- [Atomic Season Mark]: GIVEN a season with 12 episodes, WHEN marked watched, THEN all 12 episodes SHALL update in SQLite atomically and progress bar reflect 100%.
- [Up Next Computation]: GIVEN S01E01 watched on an 8-episode season, WHEN computing progress, THEN "Up Next" SHALL recommend S01E02.

### 3.2 Provable Properties (Invariants)
- P-1 (Progress Bounds): Calculated watch progress SHALL strictly satisfy `0.0 <= progress <= 100.0`.
- P-2 (Watch History Idempotency): No duplicate episode records SHALL exist in `user_watch_history`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party cloud sync (Trakt/TV Time cloud accounts).

### 4.2 Technical Constraints (RE-35)
- SQLite transactions for atomic batch watch updates.
- Leptos reactive signals for optimistic progress bar updates.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite progress tracking paired with pure, un-cluttered poster cards to establish a clean media visual standard.
- Alternatives Considered: Retaining provider badges on cards (discarded due to visual fatigue and user rejection).
- Expected Consequences: Provider and schedule metadata moves to the Show Detail page.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Clicking watch status updates progress bar in <16ms optimistically.
- Watchlist cards display pure artwork and progress without badge clutter.
- All quality gates pass cleanly.