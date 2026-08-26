# B001: Multi-Provider UK Schedule Aggregator & Custom Subscription Filter

## 1. OBJECTIVE
- INTENT: Provide multi-provider UK broadcast and streaming schedule persistence, subscription filtering in SQLite, configuration REST APIs, and a sleek, modern Leptos `/settings` toggle grid.
- GOAL: Users can configure their UK streaming services (BBC iPlayer, ITVX, Channel 4, Sky TV, Netflix UK, Disney+ UK, Apple TV+, Prime Video UK, NOW) and receive accurate, filtered schedule availability within a minimalist, high-performance UI.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The architecture is partitioned cleanly across workspace crates (RE-28, RE-31):
- `crates/shared`: Data Transfer Objects (`ProviderInfo`, `SubscriptionUpdateRequest`, `ShowProviderMapping`, `SubscriptionResponse`).
- `crates/engine`: Schema migration `0002_user_subscriptions.sql` seeding standard UK providers (`all_providers`), `user_subscriptions`, and `show_providers`. Defines and implements `SubscriptionStore` trait in `crates/engine/src/sqlite.rs`.
- `crates/backend`: Axum REST endpoints (`GET /api/v1/config/subscriptions`, `POST /api/v1/config/subscriptions`) in `crates/backend/src/routes/subscriptions.rs` with state extraction and error handling.
- `crates/frontend`: Leptos UI settings component (`SettingsView`), provider toggle grid with optimistic reactive signals, clean SVG icon assets, and sleek Midnight theme visual overhaul.

### 2.2 Interface Contracts (RE-29)
- `shared::models::ProviderInfo`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct ProviderInfo {
      pub id: String,
      pub name: String,
      pub provider_type: String,
      pub is_enabled: bool,
      pub icon_slug: Option<String>,
  }
  ```
- `shared::models::SubscriptionUpdateRequest`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct SubscriptionUpdateRequest {
      pub provider_ids: Vec<String>,
  }
  ```
- `engine::traits::SubscriptionStore`:
  ```rust
  #[async_trait]
  pub trait SubscriptionStore: Send + Sync {
      async fn get_all_providers(&self) -> Result<Vec<ProviderInfo>, EngineError>;
      async fn update_subscriptions(&self, enabled_ids: &[String]) -> Result<(), EngineError>;
      async fn is_provider_enabled(&self, provider_id: &str) -> Result<bool, EngineError>;
  }
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Subscription Persistence I/O: Trait: `SubscriptionStore` | Real impl: `crates/engine/src/sqlite.rs` (`SqliteEngine`) | Test double: `crates/engine/src/mock.rs` (`MockSubscriptionStore`)
- Schedule Aggregation Boundary: Trait: `ScheduleProvider` | Real impl: `crates/engine/src/providers/` | Test double: `crates/engine/src/mock.rs` (`MockScheduleProvider`)

### 2.4 Hyrum's Law Awareness
- Provider IDs (`bbc_iplayer`, `itvx`, `channel4`, `sky_tv`, `netflix_uk`, `disney_plus_uk`, `apple_tv_plus`, `prime_video_uk`, `now_tv`) are canonical kebab/snake case slugs used across API and frontend.
- Toggling a provider takes effect immediately in SQLite and filters all subsequent recommendation and schedule queries.

### 2.5 External Dependencies (RE-35)
- Standard existing workspace crates (`sqlx`, `axum`, `leptos`, `serde`, `tokio`). No new external crates required.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Invalid Provider ID Rejection]: GIVEN a subscription update payload containing unknown ID `"hulu_us"`, WHEN `POST /api/v1/config/subscriptions` is called, THEN return 400 Bad Request and leave existing subscriptions unchanged.
- [Default Provider Seeding]: GIVEN a clean database initialization, WHEN `get_all_providers` is executed, THEN all 9 standard UK providers SHALL be present with standard defaults.
- [Optimistic UI Toggle & Error Rollback]: GIVEN the Leptos settings grid, WHEN a user toggles a provider switch and network fails, THEN the UI SHALL roll back the toggle to its persisted state and display an inline error toast.

### 3.2 Provable Properties (Invariants)
- P-1 (Subscription Filtering Invariant): Any query for schedule drops or recommendations SHALL strictly exclude content exclusively mapped to disabled providers.
- P-2 (Data Consistency Invariant): `user_subscriptions` SHALL only reference provider IDs that exist in `all_providers`.

## 4. SUCCESS CRITERIA
- Migration `0002_user_subscriptions.sql` executes cleanly and seeds UK providers.
- `SubscriptionStore` trait implemented and verified on `SqliteEngine`.
- Axum REST endpoints `/api/v1/config/subscriptions` return 200 on valid inputs and 400 on invalid IDs.
- Leptos settings view renders a minimalist, slick provider toggle grid and syncs with backend state.
