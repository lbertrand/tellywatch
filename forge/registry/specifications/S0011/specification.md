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

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability on the `/` Dashboard route as horizontal carousels.
- State-driven: WHILE the user has no watch history (Empty State), the system SHALL render a "Trending in the UK" carousel instead of a "Because You Watched" carousel.
- State-driven: WHILE recommendations are being fetched from `/api/v1/recommendations` (Loading State), the system SHALL render a skeleton carousel row with a shimmering title bar.
- Event-driven: WHEN recommendations are successfully calculated and fetched, the system SHALL render the Populated State displaying the horizontal scroll carousel titled "Because You Watched [Title]".
- Unwanted: IF the recommendation engine encounters an error or returns zero results matching UK subscriptions, the system SHALL silently suppress the carousel to avoid broken layouts (Graceful Degradation Error State).

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and navigates to the dashboard.
2. Step 2 (Navigation): User scrolls down the dashboard feed.
3. Step 3 (Initial Observation): User observes the "Trending in the UK" carousel (since they have no watch history).
4. Step 4 (Execution): User navigates to a show detail page (e.g. "Torchwood") and marks the entire season watched, then returns to the dashboard.
5. Step 5 (Final Observation): User observes a newly populated carousel titled "Because You Watched Torchwood" filled with accurate recommendations based on their UK subscriptions.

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