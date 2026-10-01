# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings.
- GOAL: Achieve a Hybrid dynamic discovery architecture. Core offline-capable providers remain explicitly seeded, while all other providers are dynamically fetched from TMDB. The architecture enforces strict source-agnosticism for the internal domain model: internal provider IDs are completely decoupled from external sources (using UUIDs) and linked purely via the `provider_external_ids` mapping table.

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
  - `ScheduleProvider`: Renames `fetch_uk_schedule` to `fetch_schedule(region, providers)`.
- `crates/engine/src/shell/tmdb_adapter.rs`: Introduces `fetch_available_providers` method targeting `/3/watch/providers/tv` with a dynamic `watch_region` parameter. 
- `crates/engine/src/tvmaze/client.rs`: Refactors the TVMaze client to dynamically inject the region (country code). Eliminates the hardcoded `map_network_to_uk_provider` block; instead, it dynamically resolves the `provider_id` by matching the TVMaze network name against the dynamic `ProviderInfo` list provided by the engine.
- `crates/backend/src/routes/config.rs`: Injects synchronous provider synchronization using the stored region when a valid TMDB API key is saved.
- `crates/backend/src/main.rs`: Mounts an asynchronous non-blocking provider refresh worker (`spawn_provider_sync_worker`) during server bootstrap.
- `crates/frontend/src/components/settings/grid.rs`: Renders a read-only "Region: [region]" badge in the TMDB Integration header to surface the active region.

### 2.2 Interface Contracts (RE-29)
- `ScheduleProvider` Refactor:
  ```rust
  #[async_trait]
  pub trait ScheduleProvider: Send + Sync {
      async fn fetch_schedule(
          &self, 
          region: &str, 
          active_providers: &[shared::models::ProviderInfo]
      ) -> Result<Vec<shared::models::ScheduleItem>, EngineError>;
  }
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- TMDB API: Trait: `MetadataProvider` / `TmdbScheduleAdapter`
- TVMaze API: Trait: `ScheduleProvider` / `TvMazeClient`
- SQLite Provider Store: Trait: `SubscriptionStore`
- Config Store: Trait: `ConfigStore`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **TVMaze Schedule Discovery Integration:**
  - Parent Mount File: `crates/backend/src/routes/schedule.rs`
  - Call-Chain Trace: `get_schedule_handler -> ConfigStore::get_region -> SubscriptionStore::get_all_providers -> TvMazeClient::fetch_schedule(region, providers)`

### 2.5 Hyrum's Law Awareness & Design Decisions
- **Source-Agnostic Internal IDs:** Generating an ID like `tmdb_8` violates domain agnosticism because the primary key of `all_providers` becomes coupled to a specific external API. To solve this, all dynamically ingested providers will receive a dynamically generated source-agnostic `uuid` (v4) for their internal `id`. The `provider_external_ids` table maintains the strict decoupling (e.g. `uuid` -> `Tmdb` -> `8`).
- **Dynamic TVMaze Resolution:** TVMaze returns schedules with string network names (e.g. "Netflix"). Since we purged the static `netflix_uk` ID, `TvMazeClient` will now receive the live list of `all_providers` from SQLite and dynamically map the TVMaze network string to the corresponding source-agnostic UUID using string matching.
- **Region Parameterization & Localization:** By decoupling providers from regions using `provider_regions`, global providers (e.g. Netflix) can be linked to multiple regions, while local broadcasters (BBC) remain restricted to `"GB"`. When the region changes, the UI automatically filters out providers not operating in that locale.
- **Deduplication Pre-seeding:** The seeded providers (BBC, ITV, C4) are explicitly pre-mapped in `provider_external_ids` during migration. This guarantees that when the dynamic sync fetches TMDB IDs 38, 41, and 103, it successfully matches them against the existing seeds instead of creating duplicates.

### 2.6 External Dependencies (RE-35)
- **NEW DEPENDENCY REQUIRED:** The `uuid` crate (version `1.10`, features `["v4"]`) must be added to `crates/engine` and `crates/shared` to generate source-agnostic v4 UUIDs for new providers.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Source-Agnostic Generation: GIVEN a new provider from TMDB WHEN upserted THEN the system generates a random v4 UUID for `all_providers.id` and maps the TMDB ID in `provider_external_ids`.
- Cross-Regional Display Leakage: GIVEN the user's active region is "US" WHEN `get_all_providers` is called THEN BBC iPlayer is omitted from the grid because it lacks a "US" record in `provider_regions`.
- Dynamic Provenance Default: GIVEN a newly discovered provider from TMDB WHEN upserted into `user_subscriptions` THEN `provider_type` is `dynamic` and `is_enabled` defaults to 0.

### 3.2 Provable Properties (Invariants)
- P-1 (Source-Agnostic Invariant): The `all_providers.id` column MUST NOT contain data implicitly tied to external APIs (e.g., `tmdb_`) for any dynamically generated row; it MUST use UUIDs.
- P-2 (Regional Association Invariant): `get_all_providers` MUST strictly `JOIN provider_regions` and filter by the active region; it SHALL NOT return global providers unchecked.
- P-3 (Seeded Baseline Invariant): Seeded providers (BBC, ITV, C4) MUST be explicitly linked to the `"GB"` region in `provider_regions` during migration.

## 4. SUCCESS CRITERIA
- Database migration compiles and runs cleanly, generating `provider_regions` and `provider_external_ids`.
- `uuid` crate is integrated successfully for ID generation.
- The `map_network_to_uk_provider` static block in TVMaze client is replaced with dynamic name resolution against UUID-based `ProviderInfo` entries.