# S0012: UK Content Ratings & Maturity Guidance Controls

## 1. STATEMENT OF INTENT
- INTENT: Store UK BBFC content ratings (`GB` region) and allow users to configure maturity rating caps in `/settings` to filter out adult or explicit content.
- SCOPE: Content ratings SQLite columns, maturity filter setting, `/api/v1/config/maturity` REST endpoint, and Leptos BBFC rating badges (U, PG, 12, 15, 18).
- GOAL: Display clear UK BBFC content rating badges on show detail hero headers and Bobble hover cards, and enforce optional max maturity rating limits.
- CLOSED LOOP (RE-79): User adjusts max maturity rating dropdown in Settings -> Mutate maturity cap in SQLite via `POST /api/v1/config/maturity` -> Filter discovery carousels, search queries, and recommendations -> Update visible show cards in real-time to suppress titles exceeding rating threshold.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL fetch and store UK BBFC content ratings (U, PG, 12, 15, 18) for all show entries.
- State-driven: WHILE a maturity cap (e.g. "Max Rating: 12") is configured in `/settings`, the system SHALL filter out shows exceeding that rating from Discovery feeds, search results, and recommendations.
- Event-driven: WHEN a user views a show detail page or Bobble hover card, the Leptos UI SHALL render the official BBFC rating badge alongside show metadata.
- Unwanted: IF an unrated show is evaluated while a maturity cap is active, the system SHALL treat the unrated show according to the user's "Include Unrated" preference.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the application is initialized, the system SHALL set the default maturity cap to "No Limit (18)" and provision the BBFC rating mapping table.
- Ubiquitous: The system SHALL provide persistent access in `/settings` under the "Content & Privacy" tab to modify the maturity rating cap.
- State-driven: WHILE a maturity filter is active, the system SHALL render a discreet shield badge in the application header indicating the active rating cap.
- Unwanted: IF invalid maturity filter options are submitted via API, the system SHALL reject the request with HTTP 400 and maintain existing preferences.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability via the Settings view (`/settings/maturity`) and BBFC badges on show poster cards.
- State-driven: WHILE no maturity cap is configured (Empty State), the system SHALL NOT render any shield icons in the global header and all BBFC badges SHALL be visible.
- State-driven: WHILE saving a new maturity setting (Loading State), the system SHALL disable the settings dropdown and show a saving indicator.
- Event-driven: WHEN a new maturity cap is applied (Populated State), the system SHALL immediately filter all visible carousels and render a shield icon in the header indicating the active filter (e.g., "[12]").
- Unwanted: IF saving the maturity cap fails, the system SHALL render an Actionable Error State toast and revert the settings dropdown to its previous value.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and navigates to `/settings/maturity`.
2. Step 2 (Navigation): User views the "Maturity Rating Cap" configuration dropdown.
3. Step 3 (Initial Observation): User observes the default state is "No Limit (18)".
4. Step 4 (Execution): User changes the dropdown to "Max Rating: 12".
5. Step 5 (Final Observation): User observes the setting save successfully and a small shield icon "[12]" appear in the header. Returning to `/discover` reveals that BBFC 15 and 18 shows have been completely filtered out.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Maturity Rating Cap Enforcement]: GIVEN user setting "Max Rating: 12", WHEN searching or browsing Discover feeds, THEN shows rated BBFC 15 or 18 SHALL be filtered out of results.
- [BBFC Badge Rendering]: GIVEN a show with BBFC rating "15", WHEN viewing show detail page, THEN the UI SHALL render the standard red circular BBFC 15 badge.
- [Unrated Title Filter]: GIVEN user setting "Max Rating: PG" with "Include Unrated" disabled, WHEN browsing shows, THEN titles without BBFC ratings SHALL be excluded from discovery feeds.

### 3.2 Provable Properties (Invariants)
- P-1 (Maturity Cap Safety Invariant): No show exceeding the user's configured maturity cap SHALL appear in recommendations or discovery feeds.
- P-2 (BBFC Rating Normalization): Every rating stored in SQLite SHALL map to a canonical BBFC value: `U`, `PG`, `12`, `12A`, `15`, `18`, or `R18`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party parental control password locks or PIN protection (can be added in future enhancement).

### 4.2 Technical Constraints (RE-35)
- BBFC UK rating certification metadata from TMDB `content_ratings` for region `GB`.

### 4.3 Architectural Rationale
- Selected Approach: Normalized SQLite column and SQL query filter clauses combined with Leptos BBFC SVG badge components.
- Alternatives Considered: Client-side only DOM element hiding (discarded because sensitive titles would still leak in network responses).
- Expected Consequences: Requires SQL `WHERE` clauses across all show queries to incorporate the configured maturity threshold.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- BBFC maturity badges display accurately on show cards and detail pages.
- Configuring maturity caps in `/settings` reliably filters out higher-rated titles across search, discovery, and recommendations.
- All quality gates pass cleanly.