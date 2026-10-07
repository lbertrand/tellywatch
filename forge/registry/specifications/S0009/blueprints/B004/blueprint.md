# B004: Provider Family Grouping, Clean Suffix Normalization & Popularity Aggregation

## 1. OBJECTIVE
- INTENT: Satisfy S0009 by eliminating provider flavour duplication, strictly preserving all raw TMDB and TVmaze provider metadata alongside canonical groups, shortening grouped presentation titles, and computing group popularity where any variant with display priority under 50 promotes the entire family into the primary UK provider tier.
- GOAL: Preserve all incoming raw provider records in `provider_external_ids` with `raw_name` and `display_priority`, collapse multiple flavours deterministically into single canonical rows in `all_providers` with shortened names, aggregate popularity via `min(display_priority)`, and render clean grouped cards in Settings without duplicate or unshortened entries.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
- Migration `0014_provider_family_grouping.sql`:
  - Adds `raw_name TEXT` and `display_priority INTEGER` columns to `provider_external_ids`.
  - Adds `display_priority INTEGER NOT NULL DEFAULT 100` column to `all_providers`.
  - Purges any remnant UUID records and reconciles existing external IDs under canonical provider family slugs.
- `crates/engine/src/pure/provider_normalizer.rs`:
  - Enhanced `strip_suffixes` stripping channel platforms (`" Amazon Channel"`, `" Apple TV Channel"`, `" on Prime Video"`, `" Roku Channel"`) and tier markers (`" free with ads"`, `" Free with Ads"`, `" with Ads"`, `" Standard with Ads"`, `" Basic with Ads"`, `" Ad-Supported"`).
  - `group_tmdb_providers(raw_list: &[TmdbWatchProvider]) -> Vec<GroupedProvider>`: Groups raw TMDB providers by canonical slug, collects external IDs and raw names, and assigns the group's `display_priority` as the minimum `display_priority` among its members.
  - Symmetrical normalization for TVmaze networks to attach raw network names into `provider_external_ids`.
- `crates/engine/src/sqlite/subscriptions.rs`:
  - Updates `upsert_provider_with_external_id` and introduces batch upsert `upsert_provider_group` to persist raw provider details into `provider_external_ids` and the unified group into `all_providers` with aggregated `display_priority`.
  - Ensures no dynamic UUID rows are generated for known or grouped providers.
- `crates/backend/src/worker.rs`:
  - Updates `sync_tmdb_providers` to run incoming TMDB providers through `group_tmdb_providers` before persisting, ensuring raw details and unified groups are saved concurrently.
- `crates/frontend/src/components/settings/grid.rs` & `crates/shared/src/models.rs`:
  - Uses the backend-persisted `display_priority` on `ProviderInfo` to partition canonical primary services (`display_priority < 50`) and niche services (`display_priority >= 50`).
  - Displays exclusively shortened, clean family names.

### 2.2 Interface Contracts (RE-29)
- `GroupedProvider` Contract:
  - `slug: String` (e.g., `"paramount_plus"`)
  - `name: String` (e.g., `"Paramount+"`)
  - `display_priority: u32` (aggregated as `min(variants.display_priority)`)
  - `icon_slug: Option<String>`
  - `raw_variants: Vec<RawProviderVariant>`
- `RawProviderVariant` Contract:
  - `source: ExternalProviderSource`
  - `external_id: String`
  - `raw_name: String`
  - `display_priority: Option<u32>`
- `SubscriptionStore::upsert_grouped_providers(&self, region: &str, groups: &[GroupedProvider]) -> Result<(), EngineError>`:
  - Persists each raw variant to `provider_external_ids(provider_id, source, external_id, raw_name, display_priority)`.
  - Upserts the canonical group into `all_providers(id, name, provider_type, icon_slug, display_priority)`.

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Provider Normalization & Aggregation: Trait-free Pure Core `crates/engine/src/pure/provider_normalizer.rs` (100% unit-tested).
- Subscription Storage: Trait `SubscriptionStore` | Real impl: `crates/engine/src/sqlite/subscriptions.rs` | Test double: `MockSubscriptionStore`.
- Metadata Provider: Trait `MetadataProvider` | Real impl: `crates/engine/src/shell/tmdb_adapter.rs` | Test double: `MockMetadataProvider`.

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Component: `ProviderGrid` Settings Cards
  - Parent Mount File: `crates/frontend/src/components/settings/view.rs`
  - Mount Point / Shell: `SettingsModal` Subscriptions tab.
  - Route / Command: `/settings` modal.
  - Call-Chain Trace: `AppShell -> HeaderNav -> SettingsButton -> SettingsModal -> ProviderGrid`
  - Event / Trigger: User opens Settings modal or saves TMDB API key.
- Component: TMDB Ingestion Worker
  - Parent Mount File: `crates/backend/src/main.rs`
  - Mount Point / Shell: Axum backend initialization and background task supervisor.
  - Route / Command: Server boot and `POST /api/v1/config/tmdb`.
  - Call-Chain Trace: `main -> spawn_provider_sync_worker -> sync_tmdb_providers -> upsert_grouped_providers`

### 2.5 Hyrum's Law Awareness
- Callers relying on `ProviderInfo.name` to match against specific subscription flavours like "Paramount+ Amazon Channel" must instead query `provider_external_ids` by external ID. `ProviderInfo.name` is guaranteed to be the clean, shortened group name.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace crates (`sqlx`, `serde`, `leptos`, `axum`). No new third-party dependencies required.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Flavour Duplicate Elimination: GIVEN raw TMDB providers "Paramount Plus" (priority 13) and "Paramount+ Amazon Channel" (priority 65) WHEN grouped THEN a single group with slug "paramount_plus", name "Paramount+", and display priority 13 is produced.
- Suffix Stripping for Free Tiers: GIVEN raw TMDB provider "Discovery+ free with ads" WHEN normalized THEN the title is shortened to "Discovery+" without trailing tier strings.
- Popularity Promotion Under Fifty: GIVEN a provider family where base service has priority 70 but a channel flavour has priority 40 WHEN aggregated THEN the group display priority is 40 and qualifies as a primary provider.
- Raw Provider Persistence for TMDB and TVmaze: GIVEN raw providers from TMDB and TVmaze WHEN synchronized THEN their original raw names and IDs are preserved in provider_external_ids linked to the canonical group slug.
- Pre-Seeded Offline Availability: GIVEN no TMDB API key is configured WHEN retrieving providers THEN pre-seeded UK broadcasters and primary streaming services are returned with priority under 50.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Duplicate Families): No two rows in `all_providers` SHALL share the same canonical family root or derived slug.
- P-2 (Minimum Priority Invariant): The `display_priority` of a grouped provider MUST equal the minimum `display_priority` among all its associated raw external variants.
- P-3 (Full Raw Provenance): Every external provider fetched from TMDB or TVmaze MUST have an exact corresponding record in `provider_external_ids` preserving its `raw_name`.

## 4. SUCCESS CRITERIA
- Database migration `0014_provider_family_grouping.sql` successfully extends schema with zero data corruption.
- All raw TMDB and TVmaze entries are preserved in `provider_external_ids` with original names.
- Duplicate flavours collapse into single canonical groups with shortened names in `all_providers`.
- Provider groups with any variant having display priority < 50 render in the primary grid of Settings.
- Zero UUID rows generated during provider synchronization.
