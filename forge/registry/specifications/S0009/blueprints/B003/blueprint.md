# B003: Canonical Provider Normalization, Linear Channel Presentation & Legal Attribution

## 1. OBJECTIVE
- INTENT: Satisfy S0009 by establishing a pristine, data-driven canonical provider architecture, distinguishing high-level subscription umbrellas from granular linear broadcast channels, eliminating duplicate UUID providers, and ensuring legal attribution compliance for TMDB, JustWatch, and TVmaze.
- GOAL: Purge dynamic UUID duplicates, implement deterministic suffix normalization mapping raw TMDB providers 1-to-N into canonical UK slugs, render exact linear broadcast channel badges (e.g., "BBC One", "ITV1") on schedule cards, and mount required TMDB, JustWatch, and TVmaze (CC BY-SA 4.0) legal attribution in the application shell.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
- Migration `0013_clean_canonical_providers.sql`: Purges the corrupted dynamic UUID entries from `all_providers`, `provider_external_ids`, and `user_subscriptions`. Re-establishes clean canonical UK provider slugs with Free-to-Air enabled by default.
- `crates/engine/src/pure/provider_normalizer.rs`: Pure deterministic normalization engine. Filters out digital purchase stores (`" Store"`), strips channel suffixes (`" Amazon Channel"`, `" Apple TV channel"`) and plan tiers (`" with Ads"`, `" Free with Ads"`), and groups raw TMDB external IDs 1-to-N under canonical slugs.
- `crates/engine/src/sqlite/subscriptions.rs`: Updates `upsert_provider_with_external_id` to match against canonical slugs and attach external IDs without generating random UUID duplicates.
- `crates/frontend/src/views/schedule.rs`: Updates `ScheduleCard` presentation. When `network_name` is present (from TVMaze linear schedule), renders the linear channel badge (e.g. "BBC One", "ITV1") with the air time. For streaming drops, renders the streaming provider badge ("Netflix", "Prime Video").
- `crates/frontend/src/components/settings/view.rs`: Mounts the official TMDB logo, TVmaze attribution link (CC BY-SA 4.0), JustWatch credit, and mandatory legal disclaimers in the Settings modal and application footer.

### 2.2 Interface Contracts (RE-29)
- `ProviderNormalizer::normalize(raw_name: &str) -> Option<CanonicalProvider>`:
  - Input: Raw TMDB provider name (e.g., `"Paramount+ Amazon Channel"`, `"Apple TV Store"`, `"Netflix Standard with Ads"`).
  - Output: `None` if digital purchase store; `Some(CanonicalProvider)` with slug (`"paramount_plus"`), display name (`"Paramount+"`), and provider category.
- `ScheduleItem` Presentation Contract:
  - `display_channel_badge(&self) -> &str`: Returns `self.network_name.as_deref().unwrap_or(&self.provider_name)`.
  - Linear drops display `BBC One • 20:00`; streaming drops display `Netflix • Streaming Drop`.
- `SubscriptionStore::upsert_provider_with_external_id`:
  - When given an unknown external ID, queries canonical slug mapping. Attaches `(canonical_slug, source, external_id)` to `provider_external_ids` rather than creating a new UUID row in `all_providers`.

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Provider Normalization: Pure functional core `crates/engine/src/pure/provider_normalizer.rs` (100% unit-testable without I/O).
- Subscription Storage: Trait `SubscriptionStore` | Real impl: `crates/engine/src/sqlite/subscriptions.rs` | Test double: `MockSubscriptionStore`.
- Schedule Provider: Trait `ScheduleProvider` | Real impl: `crates/engine/src/tvmaze/client.rs` | Test double: `MockScheduleProvider`.

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Component: `ScheduleCard` Channel Badge
  - Parent Mount File: `crates/frontend/src/views/schedule.rs`
  - Mount Point / Shell: `ScheduleView` EPG timeline grid.
  - Route / Command: `/schedule` (default home view).
  - Call-Chain Trace: `AppShell -> ScheduleView -> ScheduleCard -> display_channel_badge`
- Component: Legal Attribution Footer (TMDB, TVmaze, JustWatch)
  - Parent Mount File: `crates/frontend/src/components/settings/view.rs`
  - Mount Point / Shell: `SettingsModal` footer section and application footer.
  - Route / Command: `/settings` dialog and main layout.
  - Call-Chain Trace: `AppShell -> HeaderNav -> SettingsButton -> SettingsModal -> AttributionFooter`
  - Visual Mock Reference: TMDB Logo Attribution Guidelines & TVmaze CC BY-SA 4.0 terms.

### 2.5 Hyrum's Law Awareness
- Schedule consumers previously expected `provider_name` to be the sole badge label. `ScheduleItem.network_name` is preserved and prioritized for visual badges while `provider_id` remains the stable filter key for user subscription filtering.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace dependencies (`serde`, `sqlx`, `leptos`). No new crates required.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- Channel Suffix Normalization: GIVEN raw TMDB provider "Paramount+ Amazon Channel" WHEN normalized THEN it maps to canonical slug "paramount_plus" with display name "Paramount+".
- Digital Store Exclusion: GIVEN raw TMDB provider "Apple TV Store" WHEN normalized THEN the normalizer returns None and excludes it from the TV subscription catalog.
- Linear Channel Priority: GIVEN a TVMaze schedule item with network_name "BBC One" and provider_name "BBC iPlayer" WHEN rendered in ScheduleCard THEN the card badge displays "BBC One" and links to "BBC iPlayer".
- Duplicate UUID Prevention: GIVEN "BBC iPlayer" exists in all_providers WHEN TVMaze returns external ID "webchannel:26" THEN the ID is attached to "bbc_iplayer" in provider_external_ids without creating a duplicate row.
- Legal Attribution Rendering: GIVEN user opens SettingsModal WHEN inspecting footer THEN the official TMDB logo, TVmaze CC BY-SA attribution link, and mandatory disclaimer text are visible.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero UUID Providers): All entries in `all_providers` MUST have deterministic, human-readable slugs. Random UUIDs are strictly prohibited.
- P-2 (Linear Preservation): Schedule drops originating from linear broadcast channels MUST render their exact `network_name` ("BBC One", "ITV1") rather than their umbrella catch-up service.
- P-3 (Legal Compliance): The application SHALL render TMDB, JustWatch, and TVmaze (CC BY-SA 4.0) attribution statements on all views where their metadata or schedules are displayed.

## 4. SUCCESS CRITERIA
- Migration `0013_clean_canonical_providers.sql` wipes legacy UUID duplicates and restores clean canonical slugs.
- All 120+ raw TMDB providers collapse deterministically into clean canonical UK providers.
- Schedule cards display "BBC One", "ITV1", etc. for live linear TV broadcasts.
- TMDB official logo, TVmaze attribution link, and legal disclaimers rendered in Settings modal.
