# S0009: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. STATEMENT OF INTENT
- INTENT: Replace hardcoded TMDB provider mappings with a dynamic ingestion engine synchronized with the TMDB API, utilizing an extensible external provider mapping table and default-enabling only free-to-air services.
- SCOPE: `crates/shared/src/models.rs`, `crates/engine/src/sqlite/mod.rs`, `crates/engine/src/traits.rs`, `crates/engine/src/shell/tmdb_adapter.rs`, `crates/backend/src/routes/config.rs`, `crates/backend/src/routes/schedule.rs`, and `crates/backend/src/main.rs`.
- GOAL: Eliminate manual database seed dependencies, decouple provider external IDs via a typed mapping table, and enforce automatic default-enabling only for free-to-air providers.
- CLOSED LOOP (RE-79): Application Boot or TMDB Key Save -> Dynamic Provider Ingestion -> SQLite `all_providers` & `provider_external_ids` -> Settings Grid renders dynamic providers (Free enabled, Paid disabled) -> Schedule Discovery filters using dynamic external IDs -> User views aggregated schedule.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The system SHALL use dynamically resolved external provider IDs from `provider_external_ids` for schedule discovery.
- Event-driven: WHEN a valid TMDB API key is saved in onboarding or settings, the system SHALL synchronously fetch available GB watch providers from TMDB `/3/watch/providers/tv?watch_region=GB` and upsert them into `all_providers` and `provider_external_ids`.
- Event-driven: WHEN the application boots with a pre-configured TMDB API key, the system SHALL spawn a background non-blocking sync task to refresh providers.
- Ubiquitous: The system SHALL enforce source typing via the `ExternalProviderSource` enum ('tmdb', 'tvmaze').
- Event-driven: WHEN a new provider is ingested or initialized in `user_subscriptions`, the system SHALL set `is_enabled = 1` for `free_to_air` providers and `is_enabled = 0` for `subscription` providers.
- Unwanted: IF the TMDB API request fails, times out, or returns HTTP 429/401, the system SHALL log a warning and proceed without disruption using existing local database state.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the application boots for the first time without a TMDB key, the system SHALL provide seeded default UK providers in `all_providers` and `provider_external_ids` with only free-to-air providers toggled on.
- Ubiquitous: The system SHALL provide persistent access via the Settings route `/settings` to inspect, toggle, and reconfigure subscription selections.
- State-driven: WHILE the user inspects subscription options in `/settings`, the system SHALL display each provider with its classification, enabled status, and logo/name.
- Unwanted: IF an unhandled database or provider error occurs, the system SHALL return an actionable error message and preserve previous subscription selections.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present provider subscription toggles within the Settings Modal grid at route `/settings`.
- State-driven: WHILE no TMDB API key is configured, the system SHALL display the baseline seeded providers with free-to-air enabled and subscriptions disabled.
- State-driven: WHILE TMDB provider synchronization is executing, the system SHALL maintain responsive UI without blocking navigation or schedule viewing.
- Event-driven: WHEN provider synchronization completes, the system SHALL reflect the refreshed providers in the Settings Modal grid upon the next load or query.
- Unwanted: IF provider synchronization encounters a network error, the system SHALL keep all previously stored providers intact and display an alert only in server logs without disrupting the UI.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots the application without an API key; baseline UK providers exist in SQLite with BBC/ITV/Channel 4 enabled and paid streaming services disabled.
2. Step 2 (Navigation): User navigates to Settings `/settings` and confirms free-to-air channels are checked and subscriptions are unchecked.
3. Step 3 (Execution): User enters and saves a valid TMDB API key in Settings or Onboarding.
4. Step 4 (Sync & Observation): The backend synchronously fetches available providers from TMDB `/3/watch/providers/tv?watch_region=GB`, upserting new providers into `all_providers` and mapping them in `provider_external_ids`.
5. Step 5 (Discovery & Closed Loop): User enables a subscription provider (e.g. Netflix) and navigates to the Schedule guide; schedule discovery dynamically queries `/3/discover/tv` using the stored dynamic external TMDB ID and returns the latest drops.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- Offline Startup: GIVEN the application boots without network access WHEN checking for provider updates THEN the system logs a network failure and serves local SQLite providers without error.
- First Run Zero-Key: GIVEN no TMDB API key is present WHEN the user visits settings THEN baseline seeded providers are returned with only free-to-air services enabled.
- Provider Deduplication: GIVEN an existing provider is fetched again from TMDB WHEN upserting THEN the system updates metadata and external mapping without duplicating rows or resetting user custom toggle state.
- Rate Limiting 429: GIVEN TMDB returns HTTP 429 Too Many Requests WHEN syncing providers THEN the system gracefully aborts the sync cycle and retains current provider data.

### 3.2 Provable Properties (Invariants)
- P-1 (Provider External ID Uniqueness): For any given source, `(provider_id, source)` MUST be unique in `provider_external_ids`.
- P-2 (Default Subscription State): Any newly created row in `user_subscriptions` MUST have `is_enabled = 1` if and only if `provider_type = 'free_to_air'`.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Adding non-UK regions to provider ingestion.
- Non-Goal: Scraping provider stream URLs directly.

### 4.2 Technical Constraints (RE-35)
- Standard Rust library, `reqwest`, `sqlx`, and `serde`. No unapproved external dependencies.

### 4.3 Architectural Rationale
- Selected Approach: Decoupled `provider_external_ids` table with `ExternalProviderSource` enum + dual trigger (synchronous on key save, non-blocking on boot).
- Alternatives Considered: Adding ad-hoc `tmdb_id` columns to `all_providers` (rejected due to schema churn across multiple aggregators).
- Expected Consequences: Requires an additional join or query when resolving external IDs for schedule discovery.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Database migration `0005_provider_external_ids.sql` is applied successfully.
- Hardcoded `map_provider_to_tmdb_id` match statement in `tmdb_adapter.rs` is replaced with dynamic lookups from `provider_external_ids`.
- Newly ingested providers have `is_enabled = 1` only for `free_to_air` services.
