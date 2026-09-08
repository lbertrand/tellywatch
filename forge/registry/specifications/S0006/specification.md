# S0006: Interactive Show Detail Page & Expanded Bobble Hover Cards

## 1. STATEMENT OF INTENT
- INTENT: Deliver rich show detail page views, backdrop hero headers, season accordion lists, and expanded 2:3 "Bobble" poster hover cards with viewport edge collision detection.
- SCOPE: `seasons` and `episodes` SQLite tables, `GET /api/v1/shows/:id` REST API endpoint, Leptos show detail page (`/shows/:id`), season accordion UI, and Bobble hover card component.
- GOAL: Provide a modern streaming visual experience with full metadata, season accordions, smooth hover zoom animations, and zero viewport edge clipping.
- CLOSED LOOP (RE-79): User hovers/clicks a 2:3 poster tile -> Fetch detailed season and episode metadata from `/api/v1/shows/:id` -> Compute viewport collision bounds and season accordion layout -> Mount Bobble hover card or transition to the full show detail view.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL serve full show details, backdrop poster paths, UK provider availability badges, season lists, and episode stills via `GET /api/v1/shows/:id`.
- Event-driven: WHEN a user navigates to `/shows/:id`, the Leptos UI SHALL render a full-width backdrop hero banner with tagline, maturity rating, provider badges, and interactive season accordion.
- State-driven: WHILE expanding a season accordion item, the UI SHALL display episode thumbnails, UK air dates, runtimes, and individual watch toggle buttons.
- Ubiquitous: The Bobble card component SHALL calculate viewport edge boundaries (`window.innerWidth`, `getBoundingClientRect()`) and expand inward (left or right) to prevent card clipping past screen edges.
- Unwanted: IF hover state is interrupted by cursor movement before expansion delay, the UI SHALL immediately cancel hover state without layout jitter.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN a user opens a show detail page for a newly added show, the system SHALL check and hydrate missing season or episode metadata from TMDB.
- Ubiquitous: The system SHALL provide persistent routing access (`/shows/:id`) directly accessible via browser history and deep links.
- State-driven: WHILE metadata is loading or imagery is decoding, the UI SHALL display shimmering placeholder skeletons.
- Unwanted: IF show metadata cannot be retrieved or an invalid show ID is requested, the system SHALL render a descriptive 404 error page with a "Return to Dashboard" recovery action.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability at the `/shows/:id` route and via poster hover interactions globally.
- State-driven: WHILE the user first accesses `/shows/:id` (Empty/Cold), the system SHALL immediately display the layout shell.
- State-driven: WHILE data is being fetched from `/api/v1/shows/:id`, the system SHALL display shimmering skeleton loaders for the hero backdrop and accordion items.
- Event-driven: WHEN data is populated, the system SHALL render the rich hero image, metadata badges, and interactive season accordions (Populated State).
- Unwanted: IF the show ID is invalid or network fails, the system SHALL display an Actionable 404 Error State with a button to return to the dashboard.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and navigates to the dashboard.
2. Step 2 (Navigation): User hovers over a show poster for 250ms or clicks it.
3. Step 3 (Initial Observation): User observes the shimmering skeleton loader while metadata is fetched.
4. Step 4 (Execution): User observes the expanded Bobble hover card, or the `/shows/:id` hero layout rendering fully.
5. Step 5 (Final Observation): User clicks a season accordion to expand it, observing episode details sliding down into view without layout clipping.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Right Viewport Boundary Collision]: GIVEN a poster card on the extreme right edge of the screen, WHEN user hovers over the card, THEN the Bobble hover card SHALL expand to the left to avoid right viewport clipping.
- [Left Viewport Boundary Collision]: GIVEN a poster card on the extreme left edge of the screen, WHEN user hovers over the card, THEN the Bobble hover card SHALL expand to the right to avoid left viewport clipping.
- [Season Accordion Navigation]: GIVEN a show with 5 seasons, WHEN user clicks Season 3 accordion header, THEN Season 3 episodes SHALL expand while collapse states of other seasons are preserved.
- [Invalid Show ID Route]: GIVEN a navigation request to `/shows/nonexistent-id`, WHEN the page loads, THEN the UI SHALL display a 404 banner with a link back to `/`.

### 3.2 Provable Properties (Invariants)
- P-1 (Viewport Containment Invariant): Expanded Bobble hover cards SHALL NEVER render outside visible browser viewport bounds (`0 <= x <= viewport_width`).
- P-2 (Accordion State Isolation): Expanding one season accordion SHALL NOT mutate the watch state or data model of other seasons.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Full-length video streaming playback (official provider deep links only).

### 4.2 Technical Constraints (RE-35)
- CSS transform animations and WebAPI `getBoundingClientRect()` for viewport collision math.
- Leptos dynamic client-side routing.

### 4.3 Architectural Rationale
- Selected Approach: Dynamic Leptos CSR route and CSS hardware-accelerated transforms for fluid hover cards and responsive season accordions.
- Alternatives Considered: Simple static tooltips (discarded due to inferior visual polish and lack of interactive action buttons).
- Expected Consequences: Requires Client-Side Rendering viewport geometry calculation in WASM.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Show Detail page (`/shows/:id`) renders hero banner, provider badges, and season accordions.
- 2:3 poster cards expand smoothly on hover with zero edge clipping across screen resolutions.
- All quality gates pass cleanly.