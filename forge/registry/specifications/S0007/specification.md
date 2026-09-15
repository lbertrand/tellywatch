# S0007: Unified Home Dashboard & Deduplicated Upcoming Drops

## 1. STATEMENT OF INTENT
- INTENT: Deliver a unified, local-first living Home Dashboard structured around "Up Next", deduplicated "Upcoming Drops", and "Trending in UK", while permanently decommissioning the linear broadcast EPG and static marketing splash page.
- SCOPE: `GET /api/v1/dashboard` aggregation endpoint, deduplicated upcoming release drop engine (next 14 days with earliest drop subtitle), Leptos `HomeView` component, and formal removal of `ScheduleView` and `MainContainer` splash hero.
- GOAL: Provide an immediate, calm, and relevant dashboard the moment the user opens the app, answering what to watch next and what drops soon on their active subscriptions, functioning resiliently offline.
- CLOSED LOOP (RE-79): App opens to Home (`/`) -> Query `/api/v1/dashboard` for user's Up Next queue, deduplicated 14-day UK premiere drops, and trending titles (sourcing from local SQLite when offline) -> Render three clean rows of pure poster cards -> User immediately clicks the next unwatched episode or explores a new drop.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL aggregate user "Up Next" items, deduplicated UK upcoming drops (next 14 days), and trending titles on enabled UK subscriptions via `GET /api/v1/dashboard`.
- Ubiquitous: The Home view SHALL display exclusively three clean, prioritized horizontal rows: "Up Next", "Upcoming Drops", and "Trending in UK".
- Ubiquitous: The "Upcoming Drops" engine SHALL evaluate release dates strictly against the user's active UK subscriptions and SHALL enforce strict title deduplication displaying at most one card per series showing the earliest upcoming drop date subtitle.
- Ubiquitous: The system SHALL permanently decommission and remove the linear broadcast EPG schedule grid (`ScheduleView`) and the static marketing splash hero (`MainContainer`).
- Event-driven: WHEN an episode is marked watched, the "Up Next" row on the dashboard SHALL update optimistically in <16ms.
- State-driven: WHILE the application is offline, the Home Dashboard SHALL populate "Up Next" from local watchlist history, "Upcoming Drops" from local cached schedule items, and "Trending" from the seeded local catalog index.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the app launches configured, the system SHALL route directly to the Home Dashboard.
- Ubiquitous: The system SHALL provide persistent access via the header `[Home]` tab to return to the dashboard from any view.
- State-driven: WHILE dashboard sections are loading, the UI SHALL display shimmering horizontal skeleton rows.
- Unwanted: IF dashboard aggregation fails, the system SHALL display a non-intrusive error banner with a "Refresh Dashboard" action.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability as the primary root view at `#home` or `/`.
- State-driven: WHILE the user has zero tracked shows, the "Up Next" row SHALL gracefully collapse, elevating "Upcoming Drops" and "Trending in UK" to prompt immediate exploration (Empty State).
- State-driven: WHILE data is fetching (Loading State), the system SHALL render 3 rows of shimmering pure card skeletons.
- Event-driven: WHEN data is loaded (Populated State), the system SHALL render smooth horizontal scroll rows of pure poster cards with zero colored badge clutter.
- Unwanted: IF backend is unreachable, the system SHALL display an actionable Error State with a "Retry Connection" button.
  Optional Wireframe / Mock:
  ```text
  +-------------------------------------------------------------+
  |  UP NEXT                                                    |
  |  [Poster S3E2]    [Poster S1E4]    [Poster S2E1]            |
  |                                                             |
  |  UPCOMING DROPS (Next 14 Days • Your Services)              |
  |  [Poster: Drops Fri]   [Poster: Drops Mon]                  |
  |                                                             |
  |  TRENDING IN THE UK                                         |
  |  [Poster]   [Poster]   [Poster]   [Poster]   [Poster]       |
  +-------------------------------------------------------------+
  ```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots `warpstream` and is greeted directly by the unified Home Dashboard.
2. Step 2 (Navigation): User views the "Up Next" row showing their current shows.
3. Step 3 (Initial Observation): User scrolls down to "Upcoming Drops" and observes single, deduplicated cards for upcoming releases (zero daytime rerun duplicates).
4. Step 4 (Execution): User clicks the next episode card in "Up Next".
5. Step 5 (Final Observation): User navigates straight into the Show Detail page to stream or mark the episode complete.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Upcoming Drops Deduplication]: GIVEN a show with 5 episodes airing over the next 14 days, WHEN "Upcoming Drops" renders, THEN exactly 1 card for that series SHALL appear showing the earliest drop date.
- [Linear EPG Decommissioning]: GIVEN the application shell, WHEN inspecting routing and components, THEN the old `ScheduleView` linear EPG grid and marketing splash hero SHALL be completely removed.
- [Cold Start Graceful Collapse]: GIVEN a brand new user with 0 tracked shows, WHEN Home loads, THEN "Up Next" row SHALL be hidden and "Trending in UK" displayed prominently.
- [Offline Dashboard Continuity]: GIVEN network disconnected, WHEN Home Dashboard mounts, THEN all 3 rows SHALL populate from local SQLite storage without errors.

### 3.2 Provable Properties (Invariants)
- P-1 (Upcoming Drops Uniqueness): The set of series in "Upcoming Drops" SHALL contain zero duplicate show IDs.
- P-2 (Subscription Filtering Invariant): All items in "Upcoming Drops" and "Trending" SHALL be available on at least one user-enabled UK provider.
- P-3 (Offline Continuity Invariant): The Home Dashboard SHALL render from local SQLite when disconnected from the internet without crashing or blank screens.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Traditional linear TV schedule feeds, aerial broadcast EPGs, or daytime rerun trackers.
- Non-Goal: Remote cloud recommendations.

### 4.2 Technical Constraints (RE-35)
- SQLite queries joining `watchlist`, `shows`, and `subscriptions`.
- Leptos horizontal scroll containers with keyboard and mouse-drag navigation.

### 4.3 Architectural Rationale
- Selected Approach: Unified dashboard consolidating Up Next, Drops, and Discovery into a single cinematic screen, removing fragmented navigation.
- Alternatives Considered: Retaining separate Schedule and Discover tabs (discarded as obsolete and cluttered).
- Expected Consequences: Complete deletion of legacy `ScheduleView` and `MainContainer` components.

## 5. TECHNICAL DEVIATIONS
- Decommissions and replaces the S0003 `ScheduleView` and `MainContainer` with the unified `HomeView`.

## 6. SUCCESS CRITERIA
- Home dashboard renders Up Next, Upcoming Drops (deduplicated), and Trending rows cleanly.
- Old Schedule tab and marketing splash screen are completely eradicated.
- Dashboard renders locally and offline from SQLite.
- All quality gates pass cleanly.
