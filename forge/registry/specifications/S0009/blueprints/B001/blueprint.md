# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings in a typed SQLite association table.
- GOAL: Achieve a Hybrid dynamic discovery architecture. Core offline-capable providers remain explicitly seeded, while all other providers are dynamically fetched and synchronized from TMDB. The domain model shifts provider categorization from inaccurate monetization types to provenance (`seeded` vs `dynamic`).

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces an extensible multi-source provider identity architecture:
- `crates/shared/src/models.rs`: Defines the `ExternalProviderSource` enum (`Tmdb`, `TvMaze`), provider payload structures (`ProviderInfo`). The semantics of `provider_type` shift from `free_to_air`/`subscription` to `seeded`/`dynamic`.
- `crates/engine/migrations/NNNN_dynamic_providers.sql` (Next available sequence): Creates `provider_external_ids` table with a CHECK constraint on `source`. Executes `DELETE FROM all_providers WHERE provider_type = 'subscription';` to purge legacy subscriptions. Executes `UPDATE all_providers SET provider_type = 'seeded' WHERE provider_type = 'free_to_air';` to align existing seeds with the new provenance semantics.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: Extends `SubscriptionStore` with `upsert_provider_with_external_id` and `get_external_ids_for_enabled_subscriptions`.
- `crates/engine/src/shell/tmdb_adapter.rs`: Introduces `fetch_available_providers` method targeting `/3/watch/providers/tv?watch_region=GB` and refactors `fetch_streaming_schedule` to consume resolved external IDs.
- `crates/backend/src/routes/config.rs`: Injects synchronous provider synchronization when a valid TMDB API key is saved.
- `crates/backend/src/main.rs`: Mounts an asynchronous non-blocking provider refresh worker (`spawn_provider_sync_worker`) during server bootstrap when a TMDB API key is configured.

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
      async fn upsert_provider_with_external_id(
          &self,
          provider: &shared::models::ProviderInfo,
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
  ) -> Result<Vec<shared::models::ProviderInfo>, EngineError>;
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- TMDB Watch Providers API: Trait: `MetadataProvider` / `TmdbScheduleAdapter` | Real impl: `crates/engine/src/shell/tmdb_adapter.rs`
- SQLite Provider Store: Trait: `SubscriptionStore` | Real impl: `crates/engine/src/sqlite/mod.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **TMDB Key Save Trigger (Synchronous Onboarding Step 1):**
  - Parent Mount File: `crates/backend/src/routes/config.rs`
  - Call-Chain Trace: `Root Router -> Config Router -> set_tmdb_key_handler -> TmdbScheduleAdapter::fetch_available_providers -> SubscriptionStore::upsert_provider_with_external_id`
  - Event: User submits TMDB key. The backend synchronously fetches and saves providers, appending them to the seeded baseline.
- **Application Startup Hook (Background Refresh):**
  - Parent Mount File: `crates/backend/src/main.rs`
  - Call-Chain Trace: `main -> spawn_provider_sync_worker -> tokio::spawn background sync -> TmdbScheduleAdapter::fetch_available_providers`
  - Event: Backend startup with non-empty TMDB API key.
- **Schedule Discovery Integration:**
  - Parent Mount File: `crates/backend/src/routes/schedule.rs`
  - Call-Chain Trace: `get_schedule_handler -> SubscriptionStore::get_external_ids_for_enabled_subscriptions -> TmdbScheduleAdapter::fetch_streaming_schedule`
  - Event: User views the schedule feed.

### 2.5 Hyrum's Law Awareness & Design Decisions
- **Provider ID Generation:** Dynamically ingested TMDB providers will generate IDs in the format `tmdb_{provider_id}`.
- **Provider Classification Fallback (Provenance Semantics):** The TMDB API does not provide monetization types globally. Therefore, `provider_type` now denotes provenance (`seeded` vs `dynamic`). All newly dynamically ingested providers MUST default to `provider_type = "dynamic"` (and thus `is_enabled = 0`). The explicitly seeded SQLite providers (BBC, ITV, C4) are transitioned to `provider_type = "seeded"` and remain `is_enabled = 1` out-of-the-box.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace crates only.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Sync Offline Resilience: GIVEN the application boots without internet access WHEN checking TMDB providers THEN the error is captured and local SQLite providers (including the seeded ones) are preserved.
- Dynamic Provenance Default: GIVEN a newly discovered provider from TMDB WHEN upserted into `user_subscriptions` THEN `provider_type` is `dynamic` and `is_enabled` defaults to 0.
- Duplicate Provider Upsert: GIVEN a provider already exists WHEN fetched again THEN its metadata is updated and user toggle state is preserved.

### 3.2 Provable Properties (Invariants)
- P-1 (Association Invariant): Every entry in `provider_external_ids` MUST reference a valid `all_providers.id`.
- P-2 (Seeded Baseline Invariant): Seeded providers (BBC, ITV, C4) MUST persist and operate offline without a TMDB key.
- P-3 (Provenance Default Invariant): For any automatically created subscription record, `is_enabled == 1` holds if and only if `provider.provider_type == "seeded"`.

## 4. SUCCESS CRITERIA
- Database migration compiles and runs cleanly, purging static subscriptions and migrating remaining seeds to `seeded` provenance.
- `map_provider_to_tmdb_id` function is removed.
- Without a TMDB key, the app still displays TVMaze UK broadcast schedules using the `seeded` providers.