# S0008: Categorized Discovery Feeds & Multi-Dimensional Filter Engine

## 1. STATEMENT OF INTENT
- INTENT: Provide categorized discovery carousels and multi-dimensional genre/year filtering end-to-end across SQLite feeds, REST endpoints, and Leptos UI.
- SCOPE: `genres`, `show_genres`, and `discovery_type` SQLite tables, `GET /api/v1/discover` REST API endpoint, Leptos `/discover` page, horizontal carousels ("Trending Now", "Popular in UK", "New Releases"), and Genre/Release Year filters.
- GOAL: Allow users to discover shows by UK popularity and genre while applying multi-dimensional filters that respect active UK subscriptions.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Discovery Carousels & Dynamic Filtering
- Ubiquitous: The engine SHALL aggregate cached popular and trending shows into categorized discovery lists filtered by the user's active UK subscriptions.
- Event-driven: WHEN a user navigates to `/discover`, the Leptos UI SHALL fetch `GET /api/v1/discover` and render horizontal row carousels with smooth scroll controls.
- State-driven: WHILE a user applies a Genre or Release Year range filter (`min_year` to `max_year`), the UI SHALL dynamically filter displayed carousel tiles in real-time.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Genre and Year Filtering]: GIVEN user selects "Sci-Fi" genre and year range 2020-2024, WHEN viewing Discover carousels, THEN only Sci-Fi shows released between 2020 and 2024 matching active UK subscriptions SHALL be displayed.

### 3.2 Provable Properties (Invariants)
- P-1 (Discovery Subscription Invariant): All items returned by `/api/v1/discover` SHALL be available on at least one user-enabled UK provider.

## 4. BOUNDARIES & CONSTRAINTS
- Non-Goal: Third-party advertisement or sponsored show placement.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Leptos Discover page renders carousels and filters shows dynamically.
- All quality gates pass cleanly.
