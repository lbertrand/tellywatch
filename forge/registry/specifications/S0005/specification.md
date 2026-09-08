# S0005: Watchlist & Episode Progress Tracking Engine

## 1. STATEMENT OF INTENT
- INTENT: Provide end-to-end watchlist management, episode watch tracking, batch season mark, watch progress percentage calculation, and "Up Next" episode recommendation.
- SCOPE: `watchlist` and `user_watch_history` SQLite tables, `/api/v1/watchlist` and `/api/v1/watch/*` REST API endpoints, Leptos 2:3 poster tile watch progress overlays, batch season controls, and "Up Next" dashboard queue component.
- GOAL: Enable users to track TV series, record episode/season progress, view progress overlays on show cards, and immediately know the next unwatched episode.
- CLOSED LOOP (RE-79): User clicks "Track" or "Mark Watched" on a show/episode -> Mutate `watchlist` and `user_watch_history` in SQLite via `/api/v1/watch/*` -> Recompute completion percentages and next unwatched episode -> Update poster accent progress bar in real-time and refresh the "Up Next" dashboard queue.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL store tracked show entries in `watchlist` and watched episode timestamps in `user_watch_history`.
- Event-driven: WHEN a user clicks "Track" or "Mark Watched" in the Leptos UI, the UI SHALL optimistically update watch signals immediately before sending HTTP requests to `/api/v1/watchlist` or `/api/v1/watch/episode`.
- State-driven: WHILE rendering show poster tiles, the UI SHALL display a discrete accent progress bar at the bottom edge reflecting calculated watch completion percentage (e.g. "12/24 episodes watched").
- Optional: WHERE an entire season is marked watched via "Mark Season Watched", the engine SHALL batch update all child episode records in `user_watch_history` in a single SQLite transaction.
- Unwanted: IF an API request to toggle watch status fails over network, the Leptos UI SHALL revert optimistic signal state and present an error toast notification.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the user views the Watchlist for the first time without tracked shows, the UI SHALL display a guided empty state prompting title discovery.
- Ubiquitous: The system SHALL provide persistent access via the top navigation bar to access the `/watchlist` view and inspect all tracked series.
- State-driven: WHILE tracking shows, the UI SHALL display real-time watch counters, completion badges, and episode count statistics.
- Unwanted: IF a user wishes to remove a show or clear watch history, the system SHALL provide an explicit confirmation prompt and execute atomic deletion without leaving orphan records.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability at the `/watchlist` route and via "Up Next" components on the dashboard.
- State-driven: WHILE the user's watchlist is empty, the system SHALL display an actionable Empty State prompting the user to "Discover Shows".
- State-driven: WHILE loading watchlist data, the system SHALL display shimmering skeleton cards for the poster grid.
- Event-driven: WHEN watchlist data is populated or a watch toggle occurs, the system SHALL render the Populated State with 2:3 poster tiles containing a discrete progress bar and "Up Next" queue updates.
- Unwanted: IF fetching or mutating watchlist state fails, the system SHALL display an Actionable Error State toast notification and rollback the optimistic UI update.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and navigates to the dashboard.
2. Step 2 (Navigation): User navigates to the `/watchlist` route or selects a show detail page.
3. Step 3 (Initial Observation): User observes the show poster tile with an empty progress bar.
4. Step 4 (Execution): User clicks the "Mark Watched" toggle on Episode 1.
5. Step 5 (Final Observation): User observes the progress bar update optimistically (<16ms) and the "Up Next" dashboard queue refresh to display Episode 2.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Batch Season Watched Transaction]: GIVEN a season with 24 episodes, WHEN user clicks "Mark Season Watched", THEN all 24 episodes SHALL be recorded in `user_watch_history` in a single atomic transaction and progress updated to 100%.
- [Up Next Calculation]: GIVEN S01E01 and S01E02 watched for a show with 10 episodes, WHEN viewing Dashboard, THEN the "Up Next" card SHALL recommend S01E03.
- [Optimistic UI Reversal on Failure]: GIVEN network failure during watch toggle, WHEN backend returns 500, THEN Leptos UI SHALL revert progress bar and show error toast.
- [Empty Watchlist State Guidance]: GIVEN an empty `watchlist` table, WHEN user navigates to `/watchlist`, THEN the UI SHALL render an actionable "Discover Shows" button linking to `/discover`.

### 3.2 Provable Properties (Invariants)
- P-1 (Watch History Uniqueness): No episode SHALL have duplicate records in `user_watch_history`.
- P-2 (Progress Overlay Boundary): Progress completion percentage SHALL always satisfy `0.0 <= progress <= 100.0`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party cloud watch history syncing (Trakt import/export deferred to future iteration).

### 4.2 Technical Constraints (RE-35)
- SQLite transactions for batch watch updates with ACID guarantees.
- Leptos reactive signals for optimistic UI state synchronization.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite watch history tables paired with reactive Leptos state signals and optimistic UI updates.
- Alternatives Considered: Full page reload on watch toggle (discarded due to slow UX and lack of optimistic responsiveness).
- Expected Consequences: Requires atomic rollbacks on client-side state if backend storage fails.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Clicking "Mark Watched" updates UI progress overlay in < 16ms (optimistic) and persists to SQLite.
- "Up Next" queue correctly identifies the next unwatched episode for all tracked shows.
- All quality gates pass cleanly.