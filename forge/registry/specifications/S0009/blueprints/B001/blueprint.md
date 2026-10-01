# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings.
- GOAL: Achieve a Hybrid dynamic discovery architecture. Core offline-capable providers remain explicitly seeded. All internal identities use source-agnostic UUIDs. The architecture introduces a self-healing mapping engine for TVMaze, organic independent linear channel discovery, and cross-API show deduplication via the prefetch worker.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces an extensible multi-source provider identity architecture and cross-API show deduplication:
- `crates/shared/src/models.rs`: Defines the `ExternalProviderSource` enum (`Tmdb`, `TvMaze`), provider payload structures (`ProviderInfo`), updates Config response models to include `region`, and adds `imdb_id`/`tvdb_id` to `ShowSearchResult` and `show_id` to `ScheduleItem`.
- `crates/engine/migrations/NNNN_dynamic_providers.sql` (Next available sequence): 
  - Creates `provider_external_ids` table.
  - Creates `provider_regions (provider_id, region)` junction table.
  - Adds `network_name TEXT` to `schedule_items`.
  - Adds `imdb_id TEXT` and `tvdb_id TEXT` to `shows`.
  - Executes `DELETE FROM all_providers WHERE provider_type = 'subscription';` to purge legacy subscriptions. 
  - Executes `UPDATE all_providers SET provider_type = 'seeded' WHERE provider_type = 'free_to_air';` to transition to provenance semantics.
  - Inserts `('bbc_iplayer', 'GB')`, `('itvx', 'GB')`, `('channel4', 'GB')` into `provider_regions` to restrict seeds to the UK.
  - Inserts TMDB and TVMaze mappings for seeds into `provider_external_ids` to prevent TMDB deduplication collisions and accelerate TVMaze routing.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: 
  - `SubscriptionStore`: Adds `upsert_provider_with_external_id` and updates `get_all_providers(region: &str)` to `JOIN provider_regions` to filter by active region. Adds `cache_tvmaze_mapping`.
  - `CatalogStore`: Adds `get_show_id_by_imdb(&self, imdb_id: &str) -> Result<Option<String>, EngineError>`. Updates `get_unhydrated_popular_shows` to return shows where `imdb_id IS NULL`. Updates `update_show_metadata` to accept and persist external IDs.
  - `ConfigStore`: Adds `get_region` (default `"GB"`) and `set_region`.
  - `ScheduleProvider`: Renames `fetch_uk_schedule` to `fetch_schedule(region, providers, store)`.
- `crates/engine/src/tmdb/prefetch/batch.rs`: Appends `&append_to_response=external_ids` to the TMDB `/3/tv/{id}` enrichment query. Extracts and saves `imdb_id` and `tvdb_id` to the database, silently seeding cross-API resolution metadata in the background. Updates the skip condition to hit the API if external IDs are missing.
- `crates/engine/src/tvmaze/client.rs`: Refactors the TVMaze client to deserialize `network.id` and `externals`. It queries `provider_external_ids` first for network mapping. It then queries the `CatalogStore` using the TVMaze `externals.imdb` ID; if found, it links the TVMaze schedule drop directly to the local TMDB `show_id`. It stores the original linear network name in `network_name`.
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
          active_providers: &[shared::models::ProviderInfo],
          store: Arc<dyn CatalogStore>
      ) -> Result<Vec<shared::models::ScheduleItem>, EngineError>;
  }
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- TMDB API: Trait: `MetadataProvider` / `TmdbScheduleAdapter`
- TVMaze API: Trait: `ScheduleProvider` / `TvMazeClient`
- SQLite Provider Store: Trait: `SubscriptionStore`
- Catalog Store: Trait: `CatalogStore`
- Config Store: Trait: `ConfigStore`

### 2.4 Hyrum's Law Awareness & Design Decisions
- **Automatic Metadata Backfilling:** By expanding the `get_unhydrated_popular_shows` SQLite query to check for `imdb_id IS NULL`, the existing backend prefetch worker will automatically backfill all 160,000 local shows on startup. It requires no manual UI buttons, operating safely within TMDB's rate limits over several hours.
- **Cross-API Deduplication (Piggybacking):** By appending `external_ids` to the existing TMDB background prefetch worker, we cache IMDB/TVDB IDs locally with zero extra API penalty. The TVMaze client then instantly resolves its schedule drops to local TMDB show IDs via local SQLite queries, completely eliminating the N+1 API bottleneck.
- **Linear Network Preservation:** The TVMaze client persists the original linear network name (e.g. "BBC One") into `schedule_items.network_name`. The SQLite schedule read query returns this linear name so users can identify the exact broadcast channel, while the underlying toggle remains bound to the umbrella UUID (`bbc_iplayer`).
- **Self-Healing TVMaze Mapping:** TVMaze returns schedules with `network.id` and `network.name`. `TvMazeNetwork` parses `id`. When fetching a schedule, if a TVMaze ID is not found in `provider_external_ids`, the client falls back to name matching. Upon successful match, the TVMaze ID is instantly cached in `provider_external_ids`.
- **Source-Agnostic Internal IDs:** Generating an ID like `tmdb_8` violates domain agnosticism because the primary key of `all_providers` becomes coupled to a specific external API. To solve this, all dynamically ingested providers receive a dynamically generated source-agnostic `uuid` (v4).

### 2.5 External Dependencies (RE-35)
- **NEW DEPENDENCY REQUIRED:** The `uuid` crate (version `1.10`, features `["v4"]`) must be added to `crates/engine` and `crates/shared` to generate source-agnostic v4 UUIDs for new providers.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Backfill Orchestration: GIVEN a show in the database has an overview but `imdb_id IS NULL` WHEN the backend starts THEN the prefetch worker fetches it from TMDB to backfill the external IDs.
- Cross-API Show Deduplication: GIVEN the TMDB prefetch worker caches `imdb_id` for "Doctor Who" WHEN TVMaze returns a schedule drop with that `imdb_id` THEN the TVMaze client resolves the drop directly to the local TMDB `show_id`.
- Linear Channel Preservation: GIVEN TVMaze returns a drop for "BBC One" WHEN rendered in the UI THEN it displays "BBC One" instead of collapsing to "BBC iPlayer".
- Auto-Discover TVMaze ID: GIVEN TVMaze returns `network { id: 12, name: "Netflix" }` WHEN it is not in `provider_external_ids` THEN the engine fuzzy matches the name to the Netflix UUID and saves `(UUID, 'tvmaze', '12')` to the database.

### 3.2 Provable Properties (Invariants)
- P-1 (Deduplication Invariant): `TvMazeClient` MUST query the local catalog by IMDb ID and assign `show_id` to the `ScheduleItem` if a match is found.
- P-2 (Linear Preservation Invariant): `schedule_items` MUST store the string `network_name` and expose it to the UI in preference over the joined `all_providers.name`.
- P-3 (Source-Agnostic Invariant): The `all_providers.id` column MUST NOT contain data implicitly tied to external APIs (e.g., `tmdb_`) for any dynamically generated row; it MUST use UUIDs.

## 4. SUCCESS CRITERIA
- Database migration compiles and runs cleanly.
- `uuid` crate is integrated successfully for ID generation.
- The prefetch worker backfills `imdb_id` on restart.
- TVMaze schedule drops successfully link to local TMDB `show_id` values.