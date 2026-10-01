# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings.
- GOAL: Achieve a Hybrid dynamic discovery architecture. Core offline-capable providers remain explicitly seeded. All internal identities use source-agnostic UUIDs. The architecture introduces a self-healing mapping engine for TVMaze, organic independent linear channel discovery, cross-API show deduplication via the prefetch worker, and a clean metadata state machine.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces an extensible multi-source provider identity architecture and cross-API show deduplication:
- `crates/shared/src/models.rs`: Defines the `ExternalProviderSource` enum (`Tmdb`, `TvMaze`), provider payload structures (`ProviderInfo`), updates Config response models to include `region`, and adds `imdb_id`/`tvdb_id` to `ShowSearchResult` and `show_id` to `ScheduleItem`.
- `crates/engine/migrations/NNNN_dynamic_providers.sql` (Next available sequence): 
  - Creates `provider_external_ids` table.
  - Creates `provider_regions (provider_id, region)` junction table.
  - Adds `network_name TEXT` to `schedule_items`.
  - Adds `imdb_id TEXT`, `tvdb_id TEXT`, and `metadata_cached INTEGER NOT NULL DEFAULT 0` to `shows`.
  - Executes `DELETE FROM all_providers WHERE provider_type = 'subscription';` to purge legacy subscriptions. 
  - Executes `UPDATE all_providers SET provider_type = 'seeded' WHERE provider_type = 'free_to_air';` to transition to provenance semantics.
  - Inserts `('bbc_iplayer', 'GB')`, `('itvx', 'GB')`, `('channel4', 'GB')` into `provider_regions` to restrict seeds to the UK.
  - Inserts TMDB and TVMaze mappings for seeds into `provider_external_ids` to prevent TMDB deduplication collisions and accelerate TVMaze routing.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: 
  - `SubscriptionStore`: Adds `upsert_provider_with_external_id` and updates `get_all_providers(region: &str)` to `JOIN provider_regions` to filter by active region. Adds `cache_tvmaze_mapping`.
  - `CatalogStore`: Adds `get_show_id_by_imdb(&self, imdb_id: &str) -> Result<Option<String>, EngineError>`. Refactors `get_shows_missing_metadata` to check `WHERE metadata_cached = 0` to abstract column-level null checks. Updates `update_show_metadata` to accept external IDs and set `metadata_cached = 1`. Refactors poster resolution to treat `NULL` as missing instead of the `'none'` magic string.
  - `ConfigStore`: Adds `get_region` (default `"GB"`) and `set_region`.
  - `ScheduleProvider`: Renames `fetch_uk_schedule` to `fetch_schedule(region, providers, store)`.
- `crates/engine/src/tmdb/prefetch/batch.rs`: Appends `&append_to_response=external_ids` to the TMDB `/3/tv/{id}` enrichment query. Extracts and saves `imdb_id` and `tvdb_id` to the database, setting the row's `metadata_cached` to `1`. Replaces all instances of the `'none'` magic string with standard `NULL` values when a poster does not exist.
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
- **Metadata State Machine (Infinite Loop Prevention):** By introducing `metadata_cached INTEGER NOT NULL DEFAULT 0` to the `shows` table, we completely eliminate messy `IS NULL` checks in the SQLite unhydrated query. The prefetch worker queries `WHERE metadata_cached = 0`. When a show is enriched, its `metadata_cached` is set to `1`. If TMDB genuinely lacks an IMDb ID, we safely store `NULL` but flag it as cached anyway, preventing the worker from infinitely retrying it. This mirrors the existing `poster_cached` architecture.
- **Magic String Elimination:** The introduction of `metadata_cached` completely detangles the metadata worker from the image downloader. The metadata worker no longer relies on the magic `'none'` string in `poster_url` to know if a show has been processed. It simply relies on `metadata_cached = 0`. When TMDB returns no poster, the worker saves `NULL`. The image downloader safely ignores `NULL` because its query strictly requires `poster_url LIKE 'http%'`.
- **Cross-API Deduplication (Piggybacking):** By appending `external_ids` to the existing TMDB background prefetch worker, we cache IMDB/TVDB IDs locally with zero extra API penalty. The TVMaze client then instantly resolves its schedule drops to local TMDB show IDs via local SQLite queries.
- **Linear Network Preservation:** The TVMaze client persists the original linear network name (e.g. "BBC One") into `schedule_items.network_name`. The SQLite schedule read query returns this linear name so users can identify the exact broadcast channel, while the underlying toggle remains bound to the umbrella UUID (`bbc_iplayer`).
- **Source-Agnostic Internal IDs:** Generating an ID like `tmdb_8` violates domain agnosticism because the primary key of `all_providers` becomes coupled to a specific external API. To solve this, all dynamically ingested providers receive a dynamically generated source-agnostic `uuid` (v4).

### 2.5 External Dependencies (RE-35)
- **NEW DEPENDENCY REQUIRED:** The `uuid` crate (version `1.10`, features `["v4"]`) must be added to `crates/engine` and `crates/shared` to generate source-agnostic v4 UUIDs for new providers.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Magic String Cleanup: GIVEN TMDB returns no poster WHEN the metadata worker processes the show THEN it stores `NULL` instead of `'none'` and the image downloader safely ignores it.
- Infinite Loop Prevention: GIVEN TMDB returns `null` for an IMDb ID WHEN the worker processes it THEN the worker stores `NULL`, sets `metadata_cached` to `1`, and safely skips it on subsequent runs.
- Backfill Orchestration: GIVEN a show in the database has an overview but `metadata_cached = 0` WHEN the backend starts THEN the prefetch worker fetches it from TMDB to backfill the external IDs and sets the flag.
- Cross-API Show Deduplication: GIVEN the TMDB prefetch worker caches `imdb_id` for "Doctor Who" WHEN TVMaze returns a schedule drop with that `imdb_id` THEN the TVMaze client resolves the drop directly to the local TMDB `show_id`.
- Linear Channel Preservation: GIVEN TVMaze returns a drop for "BBC One" WHEN rendered in the UI THEN it displays "BBC One" instead of collapsing to "BBC iPlayer".

### 3.2 Provable Properties (Invariants)
- P-1 (State Machine Invariant): `get_shows_missing_metadata` MUST abstract column-level checks to rely purely on `metadata_cached = 0`.
- P-2 (Deduplication Invariant): `TvMazeClient` MUST query the local catalog by IMDb ID and assign `show_id` to the `ScheduleItem` if a match is found.
- P-3 (Linear Preservation Invariant): `schedule_items` MUST store the string `network_name` and expose it to the UI in preference over the joined `all_providers.name`.

## 4. SUCCESS CRITERIA
- Database migration compiles and runs cleanly.
- `uuid` crate is integrated successfully for ID generation.
- The prefetch worker backfills existing shows and flags their `metadata_cached`.
- The `'none'` magic string is eliminated from the codebase in favor of `NULL`.
- TVMaze schedule drops successfully link to local TMDB `show_id` values.