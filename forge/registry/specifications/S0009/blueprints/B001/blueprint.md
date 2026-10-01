# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings.
- GOAL: Achieve a Hybrid dynamic discovery architecture. Core offline-capable providers remain explicitly seeded. All internal identities use source-agnostic UUIDs. The architecture introduces a self-healing mapping engine: TMDB IDs are ingested directly, while TVMaze network IDs are auto-discovered and cached in `provider_external_ids` on the fly.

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
  - Inserts TMDB mappings for seeds into `provider_external_ids` to prevent TMDB deduplication collisions.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: 
  - `SubscriptionStore`: Adds `upsert_provider_with_external_id` and updates `get_all_providers(region: &str)` to `JOIN provider_regions` to filter by active region. Adds `cache_tvmaze_mapping` to persist auto-discovered TVMaze IDs.
  - `ConfigStore`: Adds `get_region` (default `"GB"`) and `set_region`.
  - `ScheduleProvider`: Renames `fetch_uk_schedule` to `fetch_schedule(region, providers, external_ids)`.
- `crates/engine/src/shell/tmdb_adapter.rs`: Introduces `fetch_available_providers` method targeting `/3/watch/providers/tv` with a dynamic `watch_region` parameter. 
- `crates/engine/src/tvmaze/client.rs`: Refactors the TVMaze client to deserialize `network.id`. It queries `provider_external_ids` first; if missing, it falls back to a one-time fuzzy name match against `all_providers`. Once resolved, it signals the store to cache the TVMaze ID mapping in `provider_external_ids`.
- `crates/backend/src/routes/config.rs`: Injects synchronous provider synchronization using the stored region when a valid TMDB API key is saved.
- `crates/backend/src/main.rs`: Mounts an asynchronous non-blocking provider refresh worker (`spawn_provider_sync_worker`) during server bootstrap.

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
- **Self-Healing TVMaze Mapping:** TVMaze returns schedules with `network.id` and `network.name`. `TvMazeNetwork` will be updated to parse `id: Option<i64>`. When fetching a schedule, if a TVMaze ID is not found in `provider_external_ids`, the client falls back to name matching. Upon a successful match, the TVMaze ID is instantly cached in `provider_external_ids`. Subsequent requests will hit the cache, making TVMaze mappings auto-discoverable and performant.
- **Source-Agnostic Internal IDs:** Generating an ID like `tmdb_8` violates domain agnosticism because the primary key of `all_providers` becomes coupled to a specific external API. To solve this, all dynamically ingested providers will receive a dynamically generated source-agnostic `uuid` (v4) for their internal `id`. The `provider_external_ids` table maintains the strict decoupling (e.g. `uuid` -> `Tmdb` -> `8`).
- **Region Parameterization & Localization:** By decoupling providers from regions using `provider_regions`, global providers (e.g. Netflix) can be linked to multiple regions, while local broadcasters (BBC) remain restricted to `"GB"`. When the region changes, the UI automatically filters out providers not operating in that locale.

### 2.6 External Dependencies (RE-35)
- **NEW DEPENDENCY REQUIRED:** The `uuid` crate (version `1.10`, features `["v4"]`) must be added to `crates/engine` and `crates/shared` to generate source-agnostic v4 UUIDs for new providers.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Auto-Discover TVMaze ID: GIVEN TVMaze returns `network { id: 12, name: "Netflix" }` WHEN it is not in `provider_external_ids` THEN the engine fuzzy matches the name to the Netflix UUID and saves `(UUID, 'tvmaze', '12')` to the database.
- Cache Hit TVMaze ID: GIVEN TVMaze returns `network { id: 12, name: "Netflix" }` WHEN `12` exists in `provider_external_ids` THEN the engine bypasses string matching and resolves the UUID instantly.
- Source-Agnostic Generation: GIVEN a new provider from TMDB WHEN upserted THEN the system generates a random v4 UUID for `all_providers.id` and maps the TMDB ID in `provider_external_ids`.

### 3.2 Provable Properties (Invariants)
- P-1 (Auto-Discovery Invariant): `TvMazeClient` MUST cache successful network name matches into `provider_external_ids` using the parsed `network.id` to prevent redundant string matching on subsequent fetches.
- P-2 (Source-Agnostic Invariant): The `all_providers.id` column MUST NOT contain data implicitly tied to external APIs (e.g., `tmdb_`) for any dynamically generated row; it MUST use UUIDs.
- P-3 (Regional Association Invariant): `get_all_providers` MUST strictly `JOIN provider_regions` and filter by the active region; it SHALL NOT return global providers unchecked.

## 4. SUCCESS CRITERIA
- Database migration compiles and runs cleanly, generating `provider_regions` and `provider_external_ids`.
- `TvMazeNetwork` struct deserializes `id`.
- TVMaze client automatically populates `provider_external_ids` with TVMaze network IDs during schedule fetches.