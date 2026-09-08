# S0008: Categorized Discovery Feeds & Multi-Dimensional Filter Engine

## 1. STATEMENT OF INTENT
- INTENT: Provide categorized discovery carousels and multi-dimensional genre/year filtering end-to-end across SQLite feeds, REST endpoints, and Leptos UI.
- SCOPE: `genres`, `show_genres`, and `discovery_type` SQLite tables, `GET /api/v1/discover` REST API endpoint, Leptos `/discover` page, horizontal carousels ("Trending Now", "Popular in UK", "New Releases"), and Genre/Release Year filters.
- GOAL: Allow users to discover shows by UK popularity and genre while applying multi-dimensional filters that respect active UK subscriptions.
- CLOSED LOOP (RE-79): User adjusts genre chips or release year slider on `/discover` -> Fetch filtered discovery lists via `GET /api/v1/discover?genres=...&year_min=...` -> Filter titles against enabled UK subscriptions -> Render updated horizontal scroll carousels with matching poster tiles.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL aggregate cached popular, trending, and new release shows into categorized discovery lists filtered by the user's active UK subscriptions.
- Event-driven: WHEN a user navigates to `/discover`, the Leptos UI SHALL fetch `GET /api/v1/discover` and render horizontal row carousels with smooth scroll controls.
- State-driven: WHILE a user applies a Genre or Release Year range filter (`min_year` to `max_year`), the UI SHALL dynamically filter displayed carousel tiles in real-time.
- Unwanted: IF no shows match the combined filter criteria, the UI SHALL display a clear "No matching shows found" empty state with a "Reset Filters" action button.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the `/discover` view mounts for the first time, the system SHALL initialize available genre filters and populate default carousels.
- Ubiquitous: The system SHALL provide persistent access via the top navigation bar to access the `/discover` route from anywhere in the application.
- State-driven: WHILE discovery feeds are synchronizing with remote APIs, the UI SHALL render animated skeleton placeholders across carousel rows.
- Unwanted: IF an API error occurs while loading discovery feeds, the system SHALL display an actionable error message and provide a "Retry Loading" button.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability at the `/discover` route.
- State-driven: WHILE loading discovery feeds, the system SHALL display skeleton rows spanning the horizontal carousels (Loading State).
- State-driven: WHILE filtered results yield no shows, the system SHALL render an Empty State message "No matching shows found" and present a "Reset Filters" action button.
- Event-driven: WHEN data is populated or filters update successfully, the system SHALL render the Populated State with interactive horizontal carousels and active filter chips.
- Unwanted: IF fetching discovery data fails, the system SHALL display an Actionable Error State with a "Retry Loading" button.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and navigates to the dashboard.
2. Step 2 (Navigation): User clicks the "Discover" link in the global navigation bar.
3. Step 3 (Initial Observation): User observes skeleton loaders across multiple horizontal carousel rows.
4. Step 4 (Execution): User observes carousels populate, then clicks the "Sci-Fi" genre chip.
5. Step 5 (Final Observation): User observes the carousels filter in real-time to display only Sci-Fi shows matching their active UK subscriptions.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Genre and Year Filtering]: GIVEN user selects "Sci-Fi" genre and year range 2020-2024, WHEN viewing Discover carousels, THEN only Sci-Fi shows released between 2020 and 2024 matching active UK subscriptions SHALL be displayed.
- [Reset Filter Action]: GIVEN applied genre and year filters with zero matches, WHEN user clicks "Reset Filters", THEN all filter criteria SHALL clear and full default carousels SHALL be restored.
- [Disabled Subscription Carousel Exclusion]: GIVEN show "Star Trek: Picard" available exclusively on Paramount+ (disabled), WHEN querying `/api/v1/discover`, THEN the show SHALL NOT appear in any carousel.

### 3.2 Provable Properties (Invariants)
- P-1 (Discovery Subscription Invariant): All items returned by `/api/v1/discover` SHALL be available on at least one user-enabled UK provider.
- P-2 (Year Range Bound Invariant): Filtered discovery results SHALL strictly satisfy `min_year <= release_year <= max_year`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party advertisement feeds or sponsored show placement.

### 4.2 Technical Constraints (RE-35)
- SQLite indexed multi-table queries joining `shows`, `genres`, and `show_providers`.
- Leptos reactive signals for filter state management.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite pre-aggregated discovery cache joined against user subscriptions with client-side reactive filtering.
- Alternatives Considered: On-demand remote TMDB discover calls per filter change (discarded due to API rate limits, latency, and inability to filter by user UK subscriptions natively).
- Expected Consequences: Requires periodic sync worker updates to keep discovery feeds fresh.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Leptos `/discover` page renders categorized carousels and filters shows dynamically.
- 0 shows from disabled streaming providers appear in discovery carousels.
- All quality gates pass cleanly.