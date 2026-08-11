# S0011: "Because You Watched..." Personal Recommendation Engine

## 1. STATEMENT OF INTENT
- INTENT: Generate personal recommendation carousels on the Dashboard by combining user watched history signals with TMDB recommendation graphs.
- SCOPE: Recommendation engine, `/api/v1/recommendations` REST API endpoint, and Leptos "Because You Watched <Show>" dashboard carousels.
- GOAL: Provide relevant show recommendations tailored specifically to shows the user has completed or tracked, filtered by active UK subscriptions.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Personal Recommendation Algorithm
- Event-driven: WHEN a user completes a show or marks >50% episodes watched, the engine SHALL query TMDB recommendations for that show.
- State-driven: WHILE rendering the Dashboard, the UI SHALL display a "Because You Watched <Show Title>" carousel containing recommended shows available on the user's enabled UK providers.
- Unwanted: IF recommended shows are already present in the user's watchlist, the engine SHALL suppress them from recommendation carousels to prevent duplicate display.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Watchlist Deduplication]: GIVEN show "Doctor Who" in watchlist, WHEN recommendation engine runs for "Torchwood", THEN "Doctor Who" SHALL be omitted from the "Because You Watched Torchwood" carousel.

### 3.2 Provable Properties (Invariants)
- P-1 (Recommendation Subscription Invariant): All recommended items SHALL match at least one active user UK subscription.

## 4. BOUNDARIES & CONSTRAINTS
- Non-Goal: Third-party user tracking analytics.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Dashboard displays "Because You Watched" carousels based on watch history.
- All quality gates pass cleanly.
