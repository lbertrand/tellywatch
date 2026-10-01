# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings.
- GOAL: Achieve a Hybrid dynamic discovery architecture. Core offline-capable providers remain explicitly seeded, while all other providers are dynamically fetched from TMDB. The architecture introduces full regional localization via a `provider_regions` junction table, ensuring providers (both seeded and dynamic) only appear in the UI for their valid operating regions.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces an extensible multi-source provider identity architecture and cross-regional localization:
- `crates/shared/src/models.rs`: Defines the `ExternalProviderSource` enum (`Tmdb`, `TvMaze`), provider payload structures (`ProviderInfo`), and updates Config response models to include `region`.
- `crates/engine/migrations/NNNN_dynamic_providers.sql` (Next available sequence): 
  - Creates `provider_external_ids` table.
  - Creates `provider_regions (provider_id, region)` junction table.
  - Executes `DELETE FROM all_providers WHERE provider_type = 'subscription';` to purge legacy subscriptions. 
  - Executes `UPDATE all_providers SET provider_type = 'seeded' WHERE provider_type = 'free_to_air';` to transition to provenance semantics.
  - Inserts `('bbc_iplayer', 'GB')`, `('itvx', 'GB')`, `('channel4', 'GB')` into `provider_regions` to restrict seeds to the UK.
  - Inserts `('bbc_iplayer', 'tmdb', '38')`, `('itvx', 'tmdb', '41')`, `('channel4', 'tmdb', '103')` into `provider_external_ids` to map the seeds and prevent deduplication collisions.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: 
  - `SubscriptionStore`: Adds `upsert_provider_with_external_id` and updates `get_all_providers(region: &str)` to `JOIN provider_regions` to filter by active region.
  - `ConfigStore`: Adds `get_region` (default `"GB"`) and `set_region`.
  - `ScheduleProvider`: Renames `fetch_uk_schedule` to `fetch_schedule(region)`.
- `crates/engine/src/shell/tmdb_adapter.rs`: Introduces `fetch_available_providers` method targeting `/3/watch/providers/tv` with a dynamic `watch_region` parameter. 
- `crates/engine/src/tvmaze/client.rs`: Refactors the TVMaze client to dynamically inject the region (country code).
- `crates/backend/src/routes/config.rs`: Injects synchronous provider synchronization using the stored region when a valid TMDB API key is saved.
- `crates/backend/src/main.rs`: Mounts an asynchronous non-blocking provider refresh worker (`spawn_provider_sync_worker`) during server bootstrap.
- `crates/frontend/src/components/settings/grid.rs`: Renders a read-only "Region: [region]" badge in the TMDB Integration header to surface the active region.

### 2.2 Interface Contracts (RE-29)
- `ConfigStore` additions:
  ```rust
  #[async_trait]
  pub trait ConfigStore: Send + Sync {
      async fn get_region(&self) -> Result<String, ConfigError>;
      async fn set_region(&self, region: &str) -> Result<(), ConfigError>;
  }
  ```
- `SubscriptionStore` additions:
  ```rust
  #[async_trait]
  pub trait SubscriptionStore: Send + Sync {
      // Updated to filter by region via provider_regions table
      async fn get_all_providers(&self, region: &str) -> Result<Vec<shared::models::ProviderInfo>, EngineError>;

      async fn upsert_provider_with_external_id(
          &self,
          provider: &shared::models::ProviderInfo,
          source: ExternalProviderSource,
          external_id: &str,
          region: &str,
      ) -> Result<(), EngineError>;

      async fn get_external_ids_for_enabled_subscriptions(
          &self,
          source: ExternalProviderSource,
      ) -> Result<Vec<String>, EngineError>;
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
- TMDB API: Trait: `MetadataProvider` / `TmdbScheduleAdapter`
- TVMaze API: Trait: `ScheduleProvider` / `TvMazeClient`
- SQLite Provider Store: Trait: `SubscriptionStore`
- Config Store: Trait: `ConfigStore`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Settings Region Display (UI Component):**
  - Parent Mount File: `crates/frontend/src/components/settings/grid.rs`
  - Event: Frontend reads `GET /api/v1/config` and surfaces the `region` as a read-only badge.
- **TVMaze Schedule Discovery Integration:**
  - Parent Mount File: `crates/backend/src/routes/schedule.rs`
  - Call-Chain Trace: `get_schedule_handler -> ConfigStore::get_region -> TvMazeClient::fetch_schedule(region)`

### 2.5 Hyrum's Law Awareness & Design Decisions
- **Provider ID Generation:** By decoupling providers from regions using `provider_regions`, global providers (e.g. Netflix) can be linked to multiple regions, while local broadcasters (BBC) remain restricted to `"GB"`. When the region changes, the UI automatically filters out providers not operating in that locale.
- **Deduplication Pre-seeding:** The seeded providers (BBC, ITV, C4) are explicitly pre-mapped in `provider_external_ids` during migration. This guarantees that when the dynamic sync fetches TMDB IDs 38, 41, and 103, it successfully matches them against the existing seeds instead of creating duplicates (e.g., `tmdb_38`).
- **Provider Classification Fallback (Provenance):** The explicitly seeded SQLite providers (BBC, ITV, C4) are transitioned to `provider_type = "seeded"` and remain `is_enabled = 1`. All newly dynamically ingested providers default to `provider_type = "dynamic"` (and thus `is_enabled = 0`).

### 2.6 External Dependencies (RE-35)
- Standard existing workspace crates only.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Cross-Regional Display Leakage: GIVEN the user's active region is "US" WHEN `get_all_providers` is called THEN BBC iPlayer is omitted from the grid because it lacks a "US" record in `provider_regions`.
- Dynamic Provenance Default: GIVEN a newly discovered provider from TMDB WHEN upserted into `user_subscriptions` THEN `provider_type` is `dynamic` and `is_enabled` defaults to 0.
- Duplicate Provider Upsert: GIVEN the TMDB API returns provider 38 (BBC iPlayer) WHEN synced THEN the engine updates the existing `bbc_iplayer` row because it is pre-mapped in `provider_external_ids`, rather than creating a duplicate `tmdb_38`.

### 3.2 Provable Properties (Invariants)
- P-1 (Regional Association Invariant): `get_all_providers` MUST strictly `JOIN provider_regions` and filter by the active region; it SHALL NOT return global providers unchecked.
- P-2 (Seeded Baseline Invariant): Seeded providers (BBC, ITV, C4) MUST be explicitly linked to the `"GB"` region in `provider_regions` during migration.
- P-3 (Pre-Mapped Deduplication Invariant): Seeded providers MUST be inserted into `provider_external_ids` during migration to prevent the dynamic engine from creating shadow duplicates.

## 4. SUCCESS CRITERIA
- Database migration compiles and runs cleanly, generating `provider_regions` and `provider_external_ids`, linking the seeds.
- `map_provider_to_tmdb_id` function is removed.
- TMDB Sync requests use the region resolved from `ConfigStore`.