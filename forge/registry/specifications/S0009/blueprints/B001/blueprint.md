# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation, persisting dynamic watch provider mappings in a typed SQLite association table, and enforcing default-enabled toggles only for free-to-air providers.
- GOAL: Achieve dynamic discovery and provider synchronization for TMDB with sub-50ms local database queries, zero static match tables, and full local-first offline resilience.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces an extensible multi-source provider identity architecture:
- `crates/shared/src/models.rs`: Defines the `ExternalProviderSource` enum (`Tmdb`, `TvMaze`), provider payload structures, and external ID mappings.
- `crates/engine/migrations/0005_provider_external_ids.sql`: Creates `provider_external_ids` table with a CHECK constraint on `source`, backfills seed mappings for the 9 baseline UK providers, and updates `user_subscriptions` defaults so only `free_to_air` is enabled by default.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: Extends `SubscriptionStore` with `upsert_provider_with_external_id` and `get_external_ids_for_enabled_subscriptions`.
- `crates/engine/src/shell/tmdb_adapter.rs`: Introduces `fetch_available_providers` method targeting `/3/watch/providers/tv?watch_region=GB` and refactors `fetch_streaming_schedule` to consume resolved external IDs.
- `crates/backend/src/routes/config.rs`: Injects synchronous provider synchronization when a valid TMDB API key is saved.
- `crates/backend/src/main.rs`: Mounts an asynchronous non-blocking provider refresh task during server bootstrap when a TMDB API key is configured.

### 2.2 Interface Contracts (RE-29)
- `ExternalProviderSource`:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
  #[serde(rename_all = "snake_case")]
  pub enum ExternalProviderSource {
      Tmdb,
      TvMaze,
  }
  ```
- `SubscriptionStore` additions:
  ```rust
  #[async_trait]
  pub trait SubscriptionStore: Send + Sync {
      // existing methods...
      async fn upsert_provider_with_external_id(
          &self,
          provider: &Provider,
          source: ExternalProviderSource,
          external_id: &str,
      ) -> Result<(), EngineError>;

      async fn get_external_ids_for_enabled_subscriptions(
          &self,
          source: ExternalProviderSource,
      ) -> Result<Vec<String>, EngineError>;
  }
  ```
- `TmdbScheduleAdapter` method:
  ```rust
  pub async fn fetch_available_providers(
      &self,
      api_key: &str,
      region: &str,
  ) -> Result<Vec<TmdbWatchProviderResult>, EngineError>;
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- TMDB Watch Providers API: Trait: `MetadataProvider` / `TmdbScheduleAdapter` | Real impl: `crates/engine/src/shell/tmdb_adapter.rs` | Test double: `MockTmdbScheduleAdapter` in `crates/engine/src/shell/mock_provider.rs`
- SQLite Provider Store: Trait: `SubscriptionStore` | Real impl: `crates/engine/src/sqlite/mod.rs` | Test double: `MockSubscriptionStore` in `crates/engine/src/mock.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **TMDB Key Save Trigger (Synchronous Onboarding & Settings Sync):**
  - Parent Mount File: `crates/backend/src/routes/config.rs`
  - Mount Point / Shell: Axum Router at `POST /api/v1/config/tmdb`
  - Route / Command: `POST /api/v1/config/tmdb`
  - Call-Chain Trace: `Root Router (crates/backend/src/main.rs) -> Config Router (crates/backend/src/routes/config.rs) -> set_tmdb_key_handler -> TmdbScheduleAdapter::fetch_available_providers -> SubscriptionStore::upsert_provider_with_external_id`
  - Event / Trigger: User submits valid TMDB API key in Onboarding or Settings Modal.
- **Application Startup Hook (Background Refresh):**
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: Application bootstrap routine prior to or alongside `axum::serve`
  - Route / Command: Server boot lifecycle
  - Call-Chain Trace: `main (crates/backend/src/main.rs) -> tokio::spawn background sync -> TmdbScheduleAdapter::fetch_available_providers -> SubscriptionStore::upsert_provider_with_external_id`
  - Event / Trigger: Backend startup with non-empty TMDB API key.
- **Schedule Discovery Integration:**
  - Parent Mount File: `crates/backend/src/routes/schedule.rs`
  - Mount Point / Shell: Axum Router at `GET /api/v1/schedule`
  - Route / Command: `GET /api/v1/schedule`
  - Call-Chain Trace: `get_schedule_handler -> SubscriptionStore::get_external_ids_for_enabled_subscriptions(ExternalProviderSource::Tmdb) -> TmdbScheduleAdapter::fetch_streaming_schedule(api_key, &external_ids) -> /3/discover/tv`
  - Event / Trigger: User navigates to Schedule view or requests refreshed listings.

### 2.5 Hyrum's Law Awareness
- Existing UI components expect `all_providers.id` as a unique string identifier. Ingesting new TMDB providers will generate IDs in the format `tmdb_{provider_id}` unless matching a known canonical slug. Downstream consumers must not assume IDs are always human-readable slugs.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace crates: `sqlx`, `reqwest`, `serde`, `tokio`, `axum`. No new external crates required.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Sync Offline Resilience: GIVEN the application boots without internet access WHEN checking TMDB providers THEN the error is captured and local SQLite providers are preserved without disruption.
- Default Toggle Classification: GIVEN a newly discovered provider from TMDB WHEN upserted into `user_subscriptions` THEN `is_enabled` is set to 1 if `free_to_air` and 0 if `subscription`.
- Duplicate Provider Upsert: GIVEN a provider already exists in `all_providers` and `provider_external_ids` WHEN fetched again from TMDB THEN its metadata is updated and existing user subscription toggle is preserved.
- Dynamic Discovery Query: GIVEN enabled subscriptions contain TMDB external IDs '8' and '337' WHEN schedule discovery runs THEN TMDB discover endpoint is queried with `with_watch_providers=8` and `with_watch_providers=337` without using any hardcoded match table.

### 3.2 Provable Properties (Invariants)
- P-1 (Association Invariant): Every entry in `provider_external_ids` MUST reference a valid `all_providers.id`.
- P-2 (Source Integrity Invariant): Every `provider_external_ids.source` MUST strictly match the `ExternalProviderSource` enum.
- P-3 (Free-to-Air Default Invariant): For any automatically created subscription record, `is_enabled == 1` holds if and only if `provider.provider_type == "free_to_air"`.

## 4. SUCCESS CRITERIA
- Database migration `0005_provider_external_ids.sql` compiles and runs cleanly.
- `map_provider_to_tmdb_id` function is completely removed from the discovery call path.
- Ingestion, startup refresh, and discovery tests achieve 100% pass rate in CI.
