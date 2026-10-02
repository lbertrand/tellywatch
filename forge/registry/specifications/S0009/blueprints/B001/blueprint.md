# B001: Dynamic TMDB Provider Ingestion & Schedule Discovery

## 1. OBJECTIVE
- INTENT: Satisfies Specification S0009 by eliminating static provider ID translation and persisting dynamic watch provider mappings.
- GOAL: Achieve a Hybrid dynamic discovery architecture across TMDB and TVMaze with zero dropped shows. Core offline-capable providers remain explicitly seeded. All internal identities use source-agnostic UUIDs. The architecture introduces dynamic provider registration for TVMaze and TMDB, organic independent linear channel discovery, cross-API show deduplication via the prefetch worker, and a fast index-backed metadata state machine.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces an extensible multi-source provider identity architecture, cross-API show deduplication, and fast catalog statistics:
- `crates/shared/src/models.rs`: Defines the `ExternalProviderSource` enum (`Tmdb`, `TvMaze`), provider payload structures (`ProviderInfo`), updates Config response models to include `region`, and adds `imdb_id`/`tvdb_id` to `ShowSearchResult` and `show_id` to `ScheduleItem`.
- `crates/engine/migrations/0010_dynamic_providers.sql`: 
  - Creates `provider_external_ids` table.
  - Creates `provider_regions (provider_id, region)` junction table.
  - Purges legacy static subscription rows.
  - Links seeded UK providers (`bbc_iplayer`, `itvx`, `channel4`) to the `GB` region and seeds their initial TMDB and TVMaze external mappings.
- `crates/engine/migrations/0011_metadata_cached.sql` (or next sequence):
  - Adds `network_name TEXT` to `schedule_items`.
  - Adds `imdb_id TEXT`, `tvdb_id TEXT`, and `metadata_cached INTEGER NOT NULL DEFAULT 0` to `shows`.
  - Creates index `idx_shows_metadata_cached ON shows(metadata_cached)` to enable sub-10ms unhydrated scans and fast catalog stat queries.
- `crates/engine/src/traits.rs` & `crates/engine/src/sqlite/mod.rs`: 
  - `SubscriptionStore`: Exposes `upsert_provider_with_external_id(source, external_id, name, icon_slug, region)` and `get_all_providers(region: &str)`.
  - `ScheduleStore`: `insert_schedule_items` defensively ensures foreign key integrity so batch operations never abort unexpectedly.
  - `CatalogStore`: Adds `get_show_id_by_imdb(&self, imdb_id: &str) -> Result<Option<String>, EngineError>`. Refactors `get_shows_missing_metadata` to check `WHERE metadata_cached = 0`. Refactors `get_catalog_stats` to query indexed counts or cached counters, eliminating full-table sequential scans and bringing query latency well below 100ms.
  - `ConfigStore`: Provides `get_region` (default `"GB"`) and `set_region`.
  - `ScheduleProvider`: Refactored to accept dynamic region and provider context.
- `crates/engine/src/tvmaze/client.rs`: Refactors the TVMaze client to deserialize `network.id` and `externals`. It checks `provider_external_ids` for existing network mappings; if unmapped, it dynamically registers the network into `all_providers` via `SubscriptionStore::upsert_provider_with_external_id` (source `tvmaze`), ensuring zero dropped shows and zero foreign key violations. Resolves drops to local TMDB `show_id` via `CatalogStore::get_show_id_by_imdb`.
- `crates/backend/src/routes/config.rs`: Injects synchronous provider synchronization using the stored region when a valid TMDB API key is saved.
- `crates/backend/src/main.rs`: Mounts an asynchronous non-blocking provider refresh worker (`spawn_provider_sync_worker`) during server bootstrap.

### 2.2 Interface Contracts (RE-29)
- `ScheduleProvider` Dynamic Interface:
  ```rust
  #[async_trait]
  pub trait ScheduleProvider: Send + Sync {
      async fn fetch_schedule(
          &self, 
          region: &str, 
          active_providers: &[shared::models::ProviderInfo],
          catalog_store: Arc<dyn CatalogStore>,
          subscription_store: Arc<dyn SubscriptionStore>,
      ) -> Result<Vec<shared::models::ScheduleItem>, EngineError>;
  }
  ```
- `SubscriptionStore::upsert_provider_with_external_id`:
  ```rust
  async fn upsert_provider_with_external_id(
      &self,
      source: ExternalProviderSource,
      external_id: &str,
      name: &str,
      icon_slug: Option<&str>,
      region: &str,
  ) -> Result<ProviderInfo, EngineError>;
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- TMDB API: Trait: `MetadataProvider` / `TmdbScheduleAdapter` | Real impl: `crates/engine/src/shell/tmdb_adapter.rs` | Test double: `MockMetadataProvider`
- TVMaze API: Trait: `ScheduleProvider` / `TvMazeClient` | Real impl: `crates/engine/src/tvmaze/client.rs` | Test double: `MockScheduleProvider`
- SQLite Provider Store: Trait: `SubscriptionStore` | Real impl: `crates/engine/src/sqlite/subscriptions.rs` | Test double: `MockSubscriptionStore`
- Catalog Store: Trait: `CatalogStore` | Real impl: `crates/engine/src/sqlite/catalog.rs` | Test double: `MockCatalogStore`
- Config Store: Trait: `ConfigStore` | Real impl: `crates/engine/src/config/fs.rs` | Test double: `MockConfigStore`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Provider Sync Worker & TVMaze Ingestion:
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: Server bootstrap runtime
  - Route / Command: `GET /api/v1/schedule`, `POST /api/v1/config/tmdb`
  - Call-Chain Trace: `crates/backend/src/main.rs -> sync_uk_schedule -> TvMazeClient::fetch_schedule -> SubscriptionStore::upsert_provider_with_external_id -> ScheduleStore::insert_schedule_items`
  - Event / Trigger: Server boot and TMDB key configuration save
  - Visual Mock Reference: Settings Subscriptions Grid (`crates/frontend/src/components/settings/grid.rs`)

### 2.5 Hyrum's Law Awareness
- **Dynamic Provider Parity Across Ingestion Engines:** Both TMDB and TVMaze dynamically discover providers. No schedule drop is ever discarded due to an unmapped broadcast or cable network; every discovered network is dynamically provisioned in `all_providers` as a source-agnostic UUID provider linked to the region.
- **Defensive Transaction Atomicity:** While providers are dynamically registered, `insert_schedule_items` also validates `provider_id` existence to guard against database constraint panics.
- **Index-Backed Catalog Statistics:** `get_catalog_stats` relies on indexes (`idx_shows_metadata_cached`, `idx_shows_poster_cached`) rather than whole-table `CASE WHEN` evaluations, maintaining sub-100ms execution regardless of catalog size.
- **Source-Agnostic Internal IDs:** Internal provider IDs use UUID v4 rather than provider-prefixed strings, preserving domain purity.

### 2.6 External Dependencies (RE-35)
- `uuid`: Version `1.10`, features `["v4"]` in `crates/engine` and `crates/shared` to generate source-agnostic v4 UUIDs for newly ingested providers.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Unseen TVMaze Network Ingestion: GIVEN TVMaze returns an episode from a previously unseen network WHEN schedule sync executes THEN the engine dynamically creates a new provider in `all_providers`, links it in `provider_external_ids` for source 'tvmaze', and persists the episode with zero FK errors.
- Magic String Cleanup: GIVEN TMDB returns no poster WHEN the metadata worker processes the show THEN it stores `NULL` instead of `'none'` and the image downloader safely ignores it.
- Infinite Loop Prevention: GIVEN TMDB returns `null` for an IMDb ID WHEN the worker processes it THEN the worker stores `NULL`, sets `metadata_cached` to `1`, and safely skips it on subsequent runs.
- Backfill Orchestration: GIVEN a show in the database has an overview but `metadata_cached = 0` WHEN the backend starts THEN the prefetch worker fetches it from TMDB to backfill the external IDs and sets the flag.
- Cross-API Show Deduplication: GIVEN the TMDB prefetch worker caches `imdb_id` for a show WHEN TVMaze returns a schedule drop with that `imdb_id` THEN the TVMaze client resolves the drop directly to the local TMDB `show_id`.
- Linear Channel Preservation: GIVEN TVMaze returns a drop for "BBC One" WHEN rendered in the UI THEN it displays "BBC One" instead of collapsing to "BBC iPlayer".
- Fast Catalog Statistics: GIVEN a database containing 100,000+ shows WHEN `get_catalog_stats` is called THEN the query completes in under 100ms without triggering a slow query warning.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Dropped Shows Invariant): Every valid TVMaze schedule item MUST be persisted in `schedule_items` with a valid `provider_id` referencing `all_providers`.
- P-2 (State Machine Invariant): `get_shows_missing_metadata` MUST abstract column-level checks to rely purely on `metadata_cached = 0`.
- P-3 (Deduplication Invariant): `TvMazeClient` MUST query the local catalog by IMDb ID and assign `show_id` to the `ScheduleItem` if a match is found.
- P-4 (Linear Preservation Invariant): `schedule_items` MUST store the string `network_name` and expose it to the UI in preference over the joined `all_providers.name`.

## 4. SUCCESS CRITERIA
- Database migrations compile and apply cleanly.
- TVMaze schedule ingestion completes without foreign key constraint errors (`code: 787`).
- Zero episodes are dropped from the TVMaze schedule; all networks are mapped or dynamically provisioned.
- `get_catalog_stats` executes in under 100ms on large catalogs.
- The `'none'` magic string is eliminated from the codebase in favor of `NULL`.
- TVMaze schedule drops successfully link to local TMDB `show_id` values.
