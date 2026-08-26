# S0011: "Because You Watched..." Personal Recommendation Engine

## 1. STATEMENT OF INTENT
- INTENT: Generate personal recommendation carousels on the Dashboard by combining user watched history signals with TMDB recommendation graphs.
- SCOPE: Recommendation engine, `/api/v1/recommendations` REST API endpoint, and Leptos "Because You Watched <Show>" dashboard carousels.
- GOAL: Provide relevant show recommendations tailored specifically to shows the user has completed or tracked, filtered by active UK subscriptions.
- CLOSED LOOP (RE-79): User marks episodes watched in history -> Compute graph similarities from TMDB recommendations for tracked titles -> Filter recommendations against active UK subscriptions -> Mount "Because You Watched <Show Title>" carousels dynamically on the Dashboard.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Event-driven: WHEN a user completes a show or marks >50% episodes watched, the engine SHALL query TMDB recommendations for that show.
- State-driven: WHILE rendering the Dashboard, the UI SHALL display a "Because You Watched <Show Title>" carousel containing recommended shows available on the user's enabled UK providers.
- Unwanted: IF recommended shows are already present in the user's watchlist, the engine SHALL suppress them from recommendation carousels to prevent duplicate display.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN a user has not yet tracked or watched any shows (cold start), the system SHALL replace personal recommendation rows with a curated "Trending in the UK" row.
- Ubiquitous: The system SHALL provide persistent access on each recommendation card to dismiss or hide recommendations ("Don't show this again").
- State-driven: WHILE recommendation data is computing in the background, the UI SHALL render animated placeholder carousels.
- Unwanted: IF recommendation generation fails or network is disconnected, the system SHALL fallback to offline genre matching from the local SQLite catalog.

### 2.3 Observable Presentation / Consumer Interface (RE-79)
- Event-driven: WHEN a user marks a new show watched, the Dashboard SHALL immediately append a new "Because You Watched" row matching the newly completed show.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Watchlist Deduplication]: GIVEN show "Doctor Who" in watchlist, WHEN recommendation engine runs for "Torchwood", THEN "Doctor Who" SHALL be omitted from the "Because You Watched Torchwood" carousel.
- [Cold-Start Fallback]: GIVEN a brand-new user with 0 watched episodes, WHEN loading Dashboard, THEN UI SHALL render curated UK trending carousel instead of empty recommendation rows.
- [Dismiss Recommendation Action]: GIVEN recommended show card, WHEN user clicks "Not Interested", THEN show SHALL be persisted in `dismissed_recommendations` and removed from view.

### 3.2 Provable Properties (Invariants)
- P-1 (Recommendation Subscription Invariant): All recommended items SHALL match at least one active user UK subscription.
- P-2 (Watchlist Mutual Exclusion Invariant): No show currently in the user's active watchlist SHALL appear in recommendation carousels.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party cloud analytics or remote user profiling.

### 4.2 Technical Constraints (RE-35)
- Local SQLite `dismissed_recommendations` table and TMDB recommendation API endpoints.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite watch signals feeding TMDB recommendation graphs with strict UK subscription post-filtering.
- Alternatives Considered: Machine-learning recommendation model locally (discarded due to model size and computational footprint).
- Expected Consequences: Requires caching recommendation responses to minimize TMDB API calls.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Dashboard displays "Because You Watched" carousels based on watch history.
- Dismissed titles and active watchlist titles are suppressed from recommendation carousels.
- All quality gates pass cleanly.
