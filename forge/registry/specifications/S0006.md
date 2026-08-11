# S0006: Interactive Show Detail Page & Expanded Bobble Hover Cards

## 1. STATEMENT OF INTENT
- INTENT: Deliver rich show detail page views, backdrop hero headers, season accordion lists, and expanded 2:3 "Bobble" poster hover cards with viewport edge collision detection.
- SCOPE: `seasons` & `episodes` SQLite tables, `GET /api/v1/shows/:id` REST API endpoint, Leptos show detail page (`/shows/:id`), season accordion UI, and Bobble hover card component.
- GOAL: Provide a modern streaming visual experience ("The Netflix Look") with full metadata, season accordions, smooth hover zoom animations, and zero viewport edge clipping.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Show Detail Page & Season Accordion
- Ubiquitous: The engine SHALL serve full show details, backdrop poster paths, UK provider availability badges, season lists, and episode stills via `GET /api/v1/shows/:id`.
- Event-driven: WHEN a user navigates to `/shows/:id`, the Leptos UI SHALL render a full-width backdrop hero banner with tagline, maturity rating, provider badges, and interactive season accordion.
- State-driven: WHILE expanding a season accordion item, the UI SHALL display episode thumbnails, UK air dates, runtimes, and individual watch toggle buttons.

### 2.2 Expanded Bobble Hover Card & Collision Detection
- Event-driven: WHEN a user hovers cursor over a 2:3 show poster tile, the card SHALL smoothly scale up (zoom) and expand after 250ms into a detailed Bobble card displaying backdrop preview, summary, and action buttons.
- Ubiquitous: The Bobble card component SHALL calculate viewport edge boundaries (`window.innerWidth`, `getBoundingClientRect()`) and expand inward (left or right) to prevent card clipping past screen edges.
- Unwanted: IF hover state is interrupted by cursor movement before expansion delay, the UI SHALL immediately cancel hover state without layout jitter.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Right Viewport Boundary Collision]: GIVEN a poster card on the extreme right edge of the screen, WHEN user hovers over the card, THEN the Bobble hover card SHALL expand to the left to avoid right viewport clipping.
- [Left Viewport Boundary Collision]: GIVEN a poster card on the extreme left edge of the screen, WHEN user hovers over the card, THEN the Bobble hover card SHALL expand to the right to avoid left viewport clipping.
- [Season Accordion Navigation]: GIVEN a show with 5 seasons, WHEN user clicks Season 3 accordion header, THEN Season 3 episodes SHALL expand while collapse states of other seasons are preserved.

### 3.2 Provable Properties (Invariants)
- P-1 (Viewport Containment Invariant): Expanded Bobble hover cards SHALL NEVER render outside the visible browser viewport bounds (`0 <= x <= viewport_width`).
- P-2 (Accordion State Isolation): Expanding one season accordion SHALL NOT mutate the watch state or data model of other seasons.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Full-length video streaming playback (official provider deep links only).

### 4.2 Technical Constraints (RE-35)
- CSS transform animations and WebAPI `getBoundingClientRect()` for viewport collision math.
- Leptos dynamic component routing.

### 4.3 Architectural Rationale
- Selected Approach: End-to-end vertical thin slice connecting SQLite show/season/episode tables, Axum detail API, and Leptos show detail page + Bobble hover cards.
- Alternatives Considered: Simple static tooltip (discarded due to inferior visual polish and lack of interactive action buttons).
- Expected Consequences: Requires Client-Side Rendering (CSR) viewport geometry calculation in WASM.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Show Detail page (`/shows/:id`) renders hero banner, provider badges, and season accordions.
- 2:3 poster cards expand smoothly on hover with zero edge clipping across screen resolutions.
- All quality gates pass cleanly.
