# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings in a typed SQLite association table.
- GOAL: Achieve a Hybrid dynamic discovery architecture. Core offline-capable providers remain explicitly seeded, while all other providers are dynamically fetched and synchronized from TMDB. The domain model shifts provider categorization from inaccurate monetization types to provenance (`seeded` vs `dynamic`), and standardizes a dynamic region parameter across both TMDB and TVMaze to unblock future localization.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces an extensible multi-source provider identity architecture and standardizes region parameterization:
- `crates/shared/src/models.rs`: Defines the `ExternalProviderSource` enum (`Tmdb`, `TvMaze`), provider payload structures (`ProviderInfo`), and updates Config response models to include `region`.
- `crates/engine/migrations/NNNN_dynamic_providers.sql` (Next available sequence): Creates `provider_external_ids` table with a CHECK constraint on `source`. Executes `DELETE FROM all_providers WHERE provider_type = 'subscription';` to purge legacy subscriptions. Executes `UPDATE all_providers SET provider_type = 'seeded' WHERE provider_type = 'free_to_air';` to align existing seeds with the new provenance semantics.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: Extends `SubscriptionStore` with `upsert_provider_with_external_id` and `get_external_ids_for_enabled_subscriptions`. Adds `get_region` and `set_region` to `ConfigStore` (defaulting to `"GB"`). Renames `fetch_uk_schedule` to `fetch_schedule(region)` in `ScheduleProvider`.
- `crates/engine/src/shell/tmdb_adapter.rs`: Introduces `fetch_available_providers` method targeting `/3/watch/providers/tv` with a dynamic `watch_region` parameter. Refactors `fetch_streaming_schedule` to consume resolved external IDs and dynamic regions.
- `crates/engine/src/tvmaze/client.rs`: Refactors the TVMaze client to dynamically inject the region (country code) instead of hardcoding `country=GB`.
- `crates/backend/src/routes/config.rs`: Injects synchronous provider synchronization using the stored region when a valid TMDB API key is saved. Exposes the `region` in the `GET /api/v1/config` payload.
- `crates/backend/src/main.rs`: Mounts an asynchronous non-blocking provider refresh worker (`spawn_provider_sync_worker`) during server bootstrap.
- `crates/frontend/src/components/settings/grid.rs`: Renders a read-only "Region: [region]" badge in the TMDB Integration header to surface the active region to the user.

### 2.2 Interface Contracts (RE-29)
- `ConfigStore` additions:
  ```rust
  #[async_trait]
  pub trait ConfigStore: Send + Sync {
      // existing methods...
      async fn get_region(&self) -> Result<String, ConfigError>;
      async fn set_region(&self, region: &str) -> Result<(), ConfigError>;
  }
  ```
- `ScheduleProvider` Refactor:
  ```rust
  #[async_trait]
  pub trait ScheduleProvider: Send + Sync {
      async fn fetch_schedule(&self, region: &str) -> Result<Vec<shared::models::ScheduleItem>, EngineError>;
  }
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- TMDB Watch Providers API: Trait: `MetadataProvider` / `TmdbScheduleAdapter`
- TVMaze API: Trait: `ScheduleProvider` / `TvMazeClient`
- SQLite Provider Store: Trait: `SubscriptionStore`
- Config Store: Trait: `ConfigStore`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Settings Region Display (UI Component):**
  - Parent Mount File: `crates/frontend/src/components/settings/grid.rs`
  - Event: Frontend reads `GET /api/v1/config` and surfaces the `region` as a read-only badge (e.g., `Region: GB`) next to the Connection Status badge.
- **TVMaze Schedule Discovery Integration:**
  - Parent Mount File: `crates/backend/src/routes/schedule.rs`
  - Call-Chain Trace: `get_schedule_handler -> ConfigStore::get_region -> TvMazeClient::fetch_schedule(region)`

### 2.5 Hyrum's Law Awareness & Design Decisions
- **Region Parameterization (Cross-API):** By explicitly extracting `region` from `ConfigStore` and passing it to *both* TMDB and TVMaze rather than hardcoding `"GB"`, the entire backend architecture is immediately ready for internationalization.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace crates only.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- UI Region Badge Display: GIVEN the frontend fetches `/api/v1/config` WHEN the user views the TMDB Integration section THEN a "Region: GB" badge is rendered alongside the connection status.
- Cross-API Region Fallback: GIVEN no region is explicitly set in ConfigStore WHEN syncing providers or fetching broadcast schedules THEN the system defaults to "GB" for both TMDB `watch_region` and TVMaze `country`.

### 3.2 Provable Properties (Invariants)
- P-1 (Cross-API Region Injection Invariant): The TMDB sync engine and TVMaze client MUST dynamically read the target region from `ConfigStore` and SHALL NOT hardcode "GB" internally.

## 4. SUCCESS CRITERIA
- TVMaze client correctly consumes dynamic region parameter.
- `GET /api/v1/config` payload exposes the region, and the UI displays it.