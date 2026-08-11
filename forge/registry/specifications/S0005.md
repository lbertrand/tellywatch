# S0005: Watchlist & Episode Progress Tracking Engine

## 1. STATEMENT OF INTENT
- INTENT: Provide end-to-end watchlist management, episode watch tracking, batch season mark, watch progress percentage calculation, and "Up Next" episode recommendation.
- SCOPE: `watchlist` & `user_watch_history` SQLite tables, `/api/v1/watchlist` & `/api/v1/watch/*` REST API endpoints, Leptos 2:3 poster tile watch progress overlays, batch season controls, and "Up Next" dashboard queue component.
- GOAL: Enable users to track TV series, record episode/season progress, view progress overlays on show cards, and immediately know the next unwatched episode.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Watchlist Management & Optimistic UI Progress
- Ubiquitous: The engine SHALL store tracked show entries in `watchlist` and watched episode timestamps in `user_watch_history`.
- Event-driven: WHEN a user clicks "Track" or "Mark Watched" in the Leptos UI, the UI SHALL optimistically update watch signals immediately before sending HTTP requests to `/api/v1/watchlist` or `/api/v1/watch/episode`.
- State-driven: WHILE rendering show poster tiles, the UI SHALL display a discrete accent progress bar at the bottom edge reflecting calculated watch completion percentage (e.g. "12/24 episodes watched").
- Unwanted: IF an API request to toggle watch status fails over network, the Leptos UI SHALL revert optimistic signal state and present a error toast notification.

### 2.2 "Up Next" Episode Recommendation Algorithm
- Event-driven: WHEN the user views the Dashboard (`/`), the system SHALL query `GET /api/v1/dashboard` to calculate and return the earliest unwatched episode for every active series in the watchlist.
- Optional: WHERE an entire season is marked watched via "Mark Season Watched", the engine SHALL batch update all child episode records in `user_watch_history` in a single SQLite transaction.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Batch Season Watched Transaction]: GIVEN a season with 24 episodes, WHEN user clicks "Mark Season Watched", THEN all 24 episodes SHALL be recorded in `user_watch_history` in a single atomic transaction and progress updated to 100%.
- [Up Next Calculation]: GIVEN S01E01 and S01E02 watched for a show with 10 episodes, WHEN viewing Dashboard, THEN the "Up Next" card SHALL recommend S01E03.
- [Optimistic UI Reversal on Failure]: GIVEN network failure during watch toggle, WHEN backend returns 500, THEN Leptos UI SHALL revert progress bar and show error toast.

### 3.2 Provable Properties (Invariants)
- P-1 (Watch History Uniqueness): No episode SHALL have duplicate records in `user_watch_history`.
- P-2 (Progress Overlay Boundary): Progress completion percentage SHALL always satisfy `0.0 <= progress <= 100.0`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party cloud watch history syncing (Trakt import/export deferred).

### 4.2 Technical Constraints (RE-35)
- SQLite transactions for batch watch updates.
- Leptos reactive signals for optimistic UI state.

### 4.3 Architectural Rationale
- Selected Approach: End-to-end vertical thin slice connecting SQLite watch history, Axum progress REST API, and Leptos 2:3 card progress overlays + "Up Next" dashboard queue.
- Alternatives Considered: Full page reload on watch toggle (discarded due to slow UX and lack of optimistic responsiveness).
- Expected Consequences: Requires careful signal state handling to avoid UI flicker.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Clicking "Mark Watched" updates UI progress overlay in < 16ms (optimistic) and persists to SQLite.
- "Up Next" queue correctly identifies the next unwatched episode for all tracked shows.
- All quality gates pass cleanly.
