# B004: Provider Family Grouping, Clean Suffix Normalization & Popularity Aggregation

## 1. OBJECTIVE
- INTENT: Satisfy S0009 by eliminating provider flavour duplication, preserving raw TMDB and TVmaze provider metadata in provider_external_ids, ensuring canonical group titles in all_providers, curating an explicit primary UK provider tier decoupled from noisy TMDB numerical priority, and strictly enforcing that only free-to-air services are enabled by default while paid subscriptions remain disabled by default.
- GOAL: Eliminate flavour false drops in Settings, synchronize canonical names across schedule and settings, isolate dynamic niche providers into the collapsible secondary tier, and guarantee that paid subscriptions start disabled in database defaults and UI pass-through until explicitly toggled on by the user.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
- Migration `0014_provider_family_grouping.sql` & Storage Engine Invariants:
  - Preserves all incoming raw provider variants in `provider_external_ids(provider_id, source, external_id, raw_name, display_priority)`.
  - Maintains canonical groups in `all_providers(id, name, provider_type, icon_slug, display_priority)`.
  - Database Repair & Synchronization: Updates `all_providers.name` for existing rows to clean canonical group titles (e.g. `"Netflix UK"`, `"Apple TV+"`, `"Prime Video UK"`, `"Paramount+"`, `"Channel 4"`, `"Channel 5"`), eliminating stale flavour suffixes in the primary table.
- Default Subscription State Invariant & Pure UI Pass-Through:
  - In `crates/engine/src/sqlite/subscriptions.rs`: Resolves default `is_enabled` status such that only free-to-air broadcasters (`bbc_iplayer`, `itvx`, `channel4`, `5`) evaluate to `is_enabled = 1` in the absence of explicit `user_subscriptions` rows, whereas paid subscription providers (`netflix_uk`, `prime_video_uk`, `disney_plus_uk`, `apple_tv_plus`, `sky_tv`, `now_tv`, `paramount_plus`) and dynamic providers evaluate to `is_enabled = 0`.
  - In `crates/frontend/src/components/settings/grid.rs`: The UI takes zero enablement decisions and acts as a pure pass-through for the database-persisted or default states received from `/api/v1/config/subscriptions`.
- `crates/shared/src/models.rs`:
  - Curated Primary Tier: Introduces `is_canonical_primary_uk_provider(id: &str) -> bool` and updates `ProviderInfo::is_canonical(&self) -> bool` to check against the explicit curated UK whitelist rather than relying solely on `display_priority < 50`.
  - Flavour Protection: Refines `is_flavour_or_channel_variant(&self) -> bool` so that canonical provider IDs (`netflix_uk`, `apple_tv_plus`, etc.) are exempt from false-positive suffix drops, and display titles are cleaned before partition.
- `crates/engine/src/sqlite/provider_ingest.rs`:
  - Updates `upsert_grouped_providers_impl` to ensure `all_providers.name` is always synchronized to the canonical group name regardless of `provider_type`, preventing stale raw variant names from masking canonical entries.
- `crates/frontend/src/components/settings/grid.rs`:
  - Renders the curated primary UK providers in the main subscription grid with clean canonical titles.
  - Places all remaining dynamically discovered providers into the searchable/collapsible niche grid.

### 2.2 Interface Contracts (RE-29)
- `shared::models::is_canonical_primary_uk_provider(id: &str) -> bool`:
  - Returns true for: `bbc_iplayer`, `itvx`, `channel4`, `5`, `sky_tv`, `now_tv`, `netflix_uk`, `disney_plus_uk`, `apple_tv_plus`, `prime_video_uk`, `paramount_plus`, `discovery_plus`, `uktv_play`, `stv_player`.
- `GroupedProvider` Contract:
  - `slug: String` (e.g., `"netflix_uk"`)
  - `name: String` (e.g., `"Netflix UK"`)
  - `display_priority: u32` (aggregated as `min(variants.display_priority)`)
  - `icon_slug: Option<String>`
  - `raw_variants: Vec<RawProviderVariant>`
- `RawProviderVariant` Contract:
  - `source: ExternalProviderSource`
  - `external_id: String`
  - `raw_name: String`
  - `display_priority: Option<u32>`
- `SubscriptionStore::upsert_grouped_providers(&self, region: &str, groups: &[GroupedProvider]) -> Result<(), EngineError>`:
  - Persists each raw variant to `provider_external_ids`.
  - Upserts canonical group into `all_providers` synchronizing clean names.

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
- `ProviderInfo.name` is guaranteed to be the clean, shortened canonical family name. Callers inspecting raw upstream naming variants must query `provider_external_ids` by external ID.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace crates (`sqlx`, `serde`, `leptos`, `axum`). No new third-party dependencies required.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Flavour Duplicate Elimination: GIVEN raw TMDB providers "Paramount Plus" (priority 13) and "Paramount+ Amazon Channel" (priority 65) WHEN grouped THEN a single group with slug "paramount_plus", name "Paramount+", and display priority 13 is produced.
- Suffix Stripping for Free Tiers: GIVEN raw TMDB provider "Discovery+ free with ads" WHEN normalized THEN the title is shortened to "Discovery+" without trailing tier strings.
- Popularity Promotion Under Fifty: GIVEN a provider family where base service has priority 70 but a channel flavour has priority 40 WHEN aggregated THEN the group display priority is 40.
- Raw Provider Persistence for TMDB and TVmaze: GIVEN raw providers from TMDB and TVmaze WHEN synchronized THEN their original raw names and IDs are preserved in provider_external_ids linked to the canonical group slug.
- Pre-Seeded Offline Availability: GIVEN no TMDB API key is configured WHEN retrieving providers THEN pre-seeded UK broadcasters and primary streaming services are returned.
- Canonical Name Synchronization Invariant: GIVEN an existing provider record with name "Netflix Standard with Ads" WHEN provider groups are synchronized THEN the name in all_providers is updated to the canonical title "Netflix UK".
- Curated Primary Tier Partitioning: GIVEN a provider list containing Netflix UK, Channel 5, and Sun NXT WHEN partitioned in the settings grid THEN Netflix UK and Channel 5 render in the primary grid and Sun NXT renders in the niche grid.
- Flavour Filter Immunity For Canonical Providers: GIVEN a canonical provider whose existing title matches an ad-tier suffix WHEN filtering clean candidates in the settings grid THEN the provider is preserved and togglable.
- Default Subscription State Invariant: GIVEN newly initialized providers without custom user toggles WHEN inspecting provider subscription status THEN free-to-air services have is_enabled = true and paid subscription services have is_enabled = false.
- Alphabetical Grid Sorting (A–Z): GIVEN curated Primary UK providers and Additional/Niche providers WHEN rendered in the settings grid THEN both grids are rendered in alphabetical order (A–Z) by provider name.
- Deprecation of display_priority Column: GIVEN the database schema after migration 0015 WHEN querying all_providers THEN display_priority is dropped from all_providers and ordering is performed alphabetically.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Duplicate Families): No two rows in `all_providers` SHALL share the same canonical family root or derived slug.
- P-2 (Minimum Priority Invariant): The `display_priority` of a grouped provider MUST equal the minimum `display_priority` among all its associated raw external variants.
- P-3 (Full Raw Provenance): Every external provider fetched from TMDB or TVmaze MUST have an exact corresponding record in `provider_external_ids` preserving its `raw_name`.
- P-4 (Curated Primary Invariant): Every canonical UK provider in the curated whitelist SHALL render in the primary settings grid regardless of TMDB numerical display priority.
- P-5 (Default Subscription State Invariant): In the absence of an explicit user subscription override, is_enabled SHALL be true if and only if the provider is a free-to-air service.
- P-6 (Alphabetical Ordering Invariant): Both the Primary UK grid and the Additional/Niche grid SHALL be presented in case-insensitive alphabetical order (A–Z).

## 4. SUCCESS CRITERIA
- All raw TMDB and TVmaze entries are preserved in `provider_external_ids` with original names.
- Duplicate flavours collapse into single canonical groups with shortened names in `all_providers`.
- Core UK providers (Netflix UK, Disney+ UK, Prime Video UK, Apple TV+, Paramount+, Channel 5, BBC iPlayer, ITVX, Channel 4, Sky TV, NOW) render in the primary settings grid without flavour drop.
- Dynamic niche platforms (e.g. Sun NXT, DOCSVILLE, Horse & Country TV) are cleanly placed into the collapsible niche grid.
- Paid subscription providers default to disabled (is_enabled = false) and free-to-air providers default to enabled (is_enabled = true).
- `display_priority` column dropped from `all_providers` via migration `0015_drop_display_priority.sql`.
- Provider cards in both Primary UK and Additional/Niche tiers render in strict alphabetical order (A–Z).
- Zero UUID rows generated during provider synchronization.
