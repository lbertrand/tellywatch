# S0012: UK Content Ratings & Maturity Guidance Controls

## 1. STATEMENT OF INTENT
- INTENT: Store UK BBFC content ratings (`GB` region) and allow users to configure maturity rating caps in `/settings` to filter out adult or explicit content.
- SCOPE: Content ratings SQLite columns, maturity filter setting, `/api/v1/config/maturity` REST endpoint, and Leptos BBFC rating badges (U, PG, 12, 15, 18).
- GOAL: Display clear UK BBFC content rating badges on show detail hero headers and Bobble hover cards, and enforce optional max maturity rating limits.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Content Ratings & Maturity Filter
- Ubiquitous: The engine SHALL fetch and store UK BBFC content ratings (U, PG, 12, 15, 18) for all show entries.
- State-driven: WHILE a maturity cap (e.g. "Max Rating: 12") is configured in `/settings`, the system SHALL filter out shows exceeding that rating from Discovery feeds and search recommendations.
- Event-driven: WHEN a user views a show detail page or Bobble hover card, the Leptos UI SHALL render the official BBFC rating badge alongside show metadata.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Maturity Rating Cap Enforcement]: GIVEN user setting "Max Rating: 12", WHEN searching or browsing Discover feeds, THEN shows rated BBFC 15 or 18 SHALL be filtered out of results.

### 3.2 Provable Properties (Invariants)
- P-1 (Maturity Cap Safety Invariant): No show exceeding the user's configured maturity cap SHALL appear in recommendations or discovery feeds.

## 4. BOUNDARIES & CONSTRAINTS
- Non-Goal: Third-party parental control password locks.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- BBFC maturity badges display accurately on show cards.
- Configuring maturity caps in `/settings` filters out higher-rated titles.
- All quality gates pass cleanly.
