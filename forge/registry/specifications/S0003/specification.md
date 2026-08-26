# S0003: Multi-Provider UK Schedule Aggregator & Custom Subscription Filter

## 1. STATEMENT OF INTENT
- INTENT: Provide multi-provider UK TV broadcast and streaming schedule aggregation with custom user subscription filtering across SQLite persistence, TVMaze GB API adapters, Axum REST endpoints, and Leptos UI.
- SCOPE: `all_providers`, `user_subscriptions`, and `schedule_items` SQLite tables, TVMaze GB (`country=GB`) schedule provider adapter, `/api/v1/config/subscriptions` and `/api/v1/schedule` REST endpoints, Leptos `/settings` subscription toggle grid, and `/schedule` interactive UK TV guide view.
- GOAL: Eliminate notification fatigue and inaccurate US release dates by allowing users to toggle active UK subscriptions in Settings and immediately view verified UK schedule drops in the Schedule view.
- CLOSED LOOP (RE-79): Toggle UK provider switch in Settings UI -> Mutate `user_subscriptions` in SQLite via `POST /api/v1/config/subscriptions` -> Filter TVMaze GB schedule drops in engine query -> Render real-time updated UK TV guide in Schedule view with provider badges and deep links.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL persist user-enabled UK providers (BBC iPlayer, ITVX, Channel 4, Sky TV, Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, NOW) in the `user_subscriptions` SQLite table.
- Event-driven: WHEN a background or on-demand sync executes, the engine SHALL fetch UK broadcast listings (`country=GB`) from TVMaze and store normalized `schedule_items` in SQLite.
- State-driven: WHILE querying the schedule feed (`GET /api/v1/schedule`), the backend SHALL filter results strictly to items matching active providers in `user_subscriptions`.
- Optional: WHERE a show is available on multiple active UK providers, the engine SHALL prioritize free-to-air broadcast channels (BBC iPlayer, ITVX, Channel 4) for primary deep link generation.
- Unwanted: IF a subscription update payload contains unknown or unsupported provider IDs, the backend API SHALL return HTTP 400 Bad Request and retain existing database settings.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the database initializes on first-run, the system SHALL provision default UK providers in `all_providers` and enable all providers in `user_subscriptions`.
- Ubiquitous: The system SHALL provide persistent access via the Leptos top navigation bar and `/settings` route to inspect and reconfigure active UK subscriptions.
- State-driven: WHILE viewing the `/settings` or `/schedule` views, the system SHALL display active subscription count indicators and sync status timestamps.
- Unwanted: IF a network or storage failure occurs while saving subscription toggles, the system SHALL display an actionable error notification, revert optimistic UI toggles, and provide a reset-to-defaults option.

### 2.3 Observable Presentation / Consumer Interface (RE-79)
- Event-driven: WHEN a user toggles a provider subscription in Settings, the Leptos UI SHALL immediately refresh the `/schedule` TV guide view to show or hide relevant schedule cards without requiring a page reload.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Disabled Provider Filtering]: GIVEN a user with Netflix UK disabled and BBC iPlayer enabled, WHEN querying `/api/v1/schedule`, THEN drops exclusive to Netflix UK SHALL be excluded from the response.
- [Free-to-Air Deep Link Priority]: GIVEN a title broadcast on BBC iPlayer and streamed on Sky TV, WHEN schedule items are fetched, THEN the BBC iPlayer deep link SHALL be rendered as primary.
- [Invalid Provider Payload Rejection]: GIVEN a subscription update payload containing unknown ID "hulu_us", WHEN `POST /api/v1/config/subscriptions` is invoked, THEN return HTTP 400 Bad Request and preserve existing database state.
- [Optimistic UI Reversal on Network Error]: GIVEN a user toggling a provider in the settings grid, WHEN the backend responds with HTTP 500, THEN the Leptos UI SHALL roll back the toggle to its previous state and display an error toast.

### 3.2 Provable Properties (Invariants)
- P-1 (Subscription Filter Invariant): No schedule item returned by `/api/v1/schedule` SHALL belong to a provider where `is_enabled == 0`.
- P-2 (UK Region Invariant): Every provider record in `all_providers` SHALL represent a verified UK platform for region `GB`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Cloud user account sync, cross-device subscription syncing, or non-UK regional providers.

### 4.2 Technical Constraints (RE-35)
- `MetadataProvider` trait implementations in `crates/engine`.
- SQLite `user_subscriptions`, `all_providers`, and `schedule_items` tables with foreign key constraints.

### 4.3 Architectural Rationale
- Selected Approach: Local SQLite storage of provider preferences and TVMaze schedule cache, paired with reactive Leptos UI signals and Axum REST endpoints.
- Alternatives Considered: Live un-cached API calls on every schedule view (discarded due to TVMaze rate limits and offline unreliability).
- Expected Consequences: Requires local disk storage for schedule cache and periodic background sync calls.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Leptos `/settings` grid toggles UK subscriptions and persists changes to SQLite via REST API.
- Leptos `/schedule` view renders filtered UK schedule drops with Free-to-Air deep link priority.
- All quality gates pass cleanly.
