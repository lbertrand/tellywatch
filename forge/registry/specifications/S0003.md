# S0003: Multi-Provider UK Schedule Aggregator & Custom Subscription Filter

## 1. STATEMENT OF INTENT
- INTENT: Provide multi-provider UK TV broadcast and streaming schedule aggregation with custom user subscription filtering across backend engine and Leptos UI settings.
- SCOPE: `user_subscriptions` & `show_providers` SQLite tables, TVMaze GB (`country=GB`) & TMDB/JustWatch UK provider adapters, `/api/v1/config/subscriptions` REST endpoints, and Leptos `/settings` provider toggle grid UI.
- GOAL: Eliminate notification fatigue and inaccurate US release dates by allowing users to toggle active UK subscriptions and view verified UK availability.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Provider Settings & Data Persistence
- Ubiquitous: The engine SHALL persist user-enabled UK providers (Sky TV, BBC iPlayer, ITVX, Channel 4, Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, NOW) in the `user_subscriptions` SQLite table.
- Event-driven: WHEN a user toggles a provider switch on the Leptos `/settings` page, the UI SHALL optimistically update state and issue a `POST /api/v1/config/subscriptions` request.
- State-driven: WHILE a provider is disabled in `user_subscriptions`, the backend SHALL filter out show availability, schedule events, and recommendations exclusive to that provider across all API responses.
- Unwanted: IF a subscription update payload contains invalid or unsupported provider IDs, the backend API SHALL return HTTP 400 Bad Request and preserve existing database settings.

### 2.2 Schedule Verification & Provider Mapping
- Event-driven: WHEN periodic background sync runs, the engine SHALL query TVMaze GB listings (`country=GB`) and TMDB/JustWatch UK watch providers (`region=GB`) to populate `show_providers` and verified UK release dates.
- Optional: WHERE a show is available on multiple active user providers, the engine SHALL prioritize free-to-air UK broadcast channels (BBC iPlayer, ITVX, Channel 4) for direct deep link generation.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Disabled Provider Filtering]: GIVEN a user with Netflix UK enabled and NOW disabled, WHEN querying `/api/v1/discover`, THEN content exclusive to NOW SHALL be omitted from all carousel recommendations.
- [Multi-Provider Deep Link Priority]: GIVEN a title available on BBC iPlayer and Sky TV, WHEN a user with BBC iPlayer enabled views provider details, THEN the BBC iPlayer deep link SHALL be rendered as primary.
- [Settings Persistence across Restarts]: GIVEN a user updating subscription preferences, WHEN the `warpstream` application is restarted, THEN the Leptos `/settings` page SHALL accurately reload the stored active providers from SQLite.

### 3.2 Provable Properties (Invariants)
- P-1 (Subscription Filter Invariant): No discovery card or schedule drop SHALL be proposed for a provider absent from `user_subscriptions`.
- P-2 (UK Region Verification Invariant): Every provider record in `show_providers` SHALL be mapped to a valid `tmdb_provider_id` for region `GB`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Cloud user account sync, third-party user profile tracking.

### 4.2 Technical Constraints (RE-35)
- `MetadataProvider` trait implementation for `TMDBProvider` and `TVMazeProvider`.
- SQLite `user_subscriptions`, `all_providers`, and `show_providers` join tables.

### 4.3 Architectural Rationale
- Selected Approach: End-to-end vertical thin slice connecting SQLite subscription tables, REST configuration API, and Leptos `/settings` toggle grid.
- Alternatives Considered: Hardcoded provider lists (discarded due to lack of personalization and notification fatigue).
- Expected Consequences: Requires background HTTP calls to TVMaze and TMDB during sync cycles.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Leptos `/settings` page renders subscription toggles and updates SQLite settings via REST API.
- 0 recommendations generated for disabled providers in automated BDD integration tests.
- All quality gates pass cleanly.
