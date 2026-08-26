# B001: Multi-Provider UK Schedule Aggregator & Custom Subscription Filter

## 1. OBJECTIVE
- INTENT: Implement multi-provider UK TV broadcast and streaming schedule aggregation with custom user subscription filtering across SQLite persistence, TVMaze GB API adapters, Axum REST endpoints, and Leptos UI to satisfy S0003.
- GOAL: Deliver a fully wired, interactive UK TV guide where users configure UK streaming/broadcast subscriptions in Settings and immediately view accurately filtered schedule drops with Free-to-Air priority, 2:3 aspect ratio cards, and zero layout shift skeleton loaders.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The architecture is structured across workspace crates adhering to pure/shell separation (RE-28, RE-31) and vertical slices (RE-30):
- `crates/shared`: Common Data Transfer Objects (`ProviderInfo`, `SubscriptionUpdateRequest`, `ScheduleItem`, `ShowProviderMapping`). Zero side effects.
- `crates/engine`: SQLite migration `0002_uk_providers_and_schedule.sql`, `SubscriptionStore` and `ScheduleStore` traits on `SqliteEngine`, and `TvMazeClient` adapter querying `http://api.tvmaze.com/schedule?country=GB`.
- `crates/backend`: Axum REST endpoints `/api/v1/config/subscriptions` and `/api/v1/schedule` with query-level subscription filtering.
- `crates/frontend`: Leptos client with tab navigation (`active_tab` signal for `Discover`, `Schedule`, `Settings`), Cinematic Midnight theme layout (`#0B0F19`, `#111827`, `#6366F1` / `#38BDF8`), and interactive `SettingsView` & `ScheduleView`.

### 2.2 Interface Contracts (RE-29)
- `shared::models::ProviderInfo`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct ProviderInfo {
      pub id: String,
      pub name: String,
      pub provider_type: String, // "free_to_air" | "subscription"
      pub is_enabled: bool,
      pub icon_slug: Option<String>,
  }
  ```
- `shared::models::SubscriptionUpdateRequest`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct SubscriptionUpdateRequest {
      pub enabled_provider_ids: Vec<String>,
  }
  ```
- `shared::models::ScheduleItem`:
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct ScheduleItem {
      pub id: String,
      pub show_title: String,
      pub episode_title: String,
      pub season_number: u32,
      pub episode_number: u32,
      pub air_date: String,
      pub air_time: String,
      pub provider_id: String,
      pub provider_name: String,
      pub is_free_to_air: bool,
      pub deep_link: Option<String>,
      pub poster_url: Option<String>,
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
- `engine::traits::ScheduleStore`:
  ```rust
  #[async_trait]
  pub trait ScheduleStore: Send + Sync {
      async fn get_filtered_schedule(&self) -> Result<Vec<ScheduleItem>, EngineError>;
      async fn insert_schedule_items(&self, items: &[ScheduleItem]) -> Result<(), EngineError>;
  }
  ```
- `engine::traits::ScheduleProvider`:
  ```rust
  #[async_trait]
  pub trait ScheduleProvider: Send + Sync {
      async fn fetch_uk_schedule(&self) -> Result<Vec<ScheduleItem>, EngineError>;
  }
  ```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Subscription Persistence I/O: Trait: `SubscriptionStore` | Real impl: `crates/engine/src/sqlite.rs` (`SqliteEngine`) | Test double: `crates/engine/src/mock.rs` (`MockSubscriptionStore`)
- Schedule Persistence I/O: Trait: `ScheduleStore` | Real impl: `crates/engine/src/sqlite.rs` (`SqliteEngine`) | Test double: `crates/engine/src/mock.rs` (`MockScheduleStore`)
- TVMaze Schedule Network I/O: Trait: `ScheduleProvider` | Real impl: `crates/engine/src/tvmaze/client.rs` (`TvMazeClient`) | Test double: `crates/engine/src/tvmaze/mock.rs` (`MockScheduleProvider`)

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82)
- `App` Shell Router: Mount point: `crates/frontend/src/app.rs` | Route/Tab: `active_tab` signal (`Discover`, `Schedule`, `Settings`) | Trigger: Header navigation tab clicks.
- `SettingsView`: Mount point: `App` shell container when `active_tab == NavTab::Settings` | Route: `/settings` tab | Trigger: User toggles provider cards or clicks "Reset to Defaults".
- `ScheduleView`: Mount point: `App` shell container when `active_tab == NavTab::Schedule` | Route: `/schedule` tab | Trigger: Mount initiates async schedule fetch with skeleton loader, displaying filtered 2:3 poster cards.

### 2.5 Hyrum's Law Awareness
- Canonical provider IDs (`bbc_iplayer`, `itvx`, `channel4`, `sky_tv`, `netflix_uk`, `disney_plus_uk`, `apple_tv_plus`, `prime_video_uk`, `now_tv`) are strictly snake_case identifiers.
- Free-to-Air broadcast channels are prioritized when generating deep links for titles available across multiple platforms.

### 2.6 External Dependencies (RE-35)
- Standard existing workspace dependencies (`sqlx`, `reqwest`, `serde`, `leptos`, `axum`). No new external dependencies required.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Disabled Provider Filtering]: GIVEN a user with Netflix UK disabled, WHEN querying `/api/v1/schedule`, THEN drops exclusive to Netflix UK SHALL be excluded from the response.
- [Free-to-Air Priority]: GIVEN a show available on BBC iPlayer and Sky TV, WHEN schedule items are fetched, THEN the BBC iPlayer deep link SHALL be prioritized.
- [Invalid Provider ID Rejection]: GIVEN a subscription update payload with unknown ID `"hulu_us"`, WHEN `POST /api/v1/config/subscriptions` is invoked, THEN return 400 Bad Request and leave existing database state intact.
- [Optimistic UI Toggle & Error Rollback]: GIVEN the Leptos settings grid, WHEN a user toggles a provider switch and network fails, THEN the UI SHALL roll back the toggle to its persisted state and display an error toast.
- [Shimmering Skeleton Loader Display]: GIVEN schedule items are being loaded asynchronously, WHEN the Schedule view mounts, THEN shimmering skeleton placeholders SHALL be rendered with zero layout shift.

### 3.2 Provable Properties (Invariants)
- P-1 (Subscription Filter Invariant): No schedule drop SHALL be returned for a provider where `is_enabled == 0` in `user_subscriptions`.
- P-2 (UK Region Invariant): Every provider record in `all_providers` SHALL represent a verified UK platform.
- P-3 (Card Geometry Invariant): All show cards rendered in the Schedule view SHALL strictly enforce the 2:3 aspect ratio (`aspect-[2/3]`).

## 4. SUCCESS CRITERIA
- Migration `0002_uk_providers_and_schedule.sql` initializes provider and schedule tables with foreign key constraints.
- `SubscriptionStore`, `ScheduleStore`, and `ScheduleProvider` traits are implemented and verified via unit tests and mock doubles.
- Axum endpoints `/api/v1/config/subscriptions` and `/api/v1/schedule` return filtered results adhering to contract types.
- Leptos navigation router switches views smoothly under the Cinematic Midnight design palette.
- Leptos `/settings` toggle grid mutates subscriptions optimistically with rollback on error.
- Leptos `/schedule` view renders filtered UK schedule drops with Free-to-Air priority, provider badges, skeleton loaders, and 2:3 aspect ratio cards.
- All quality gates pass cleanly.
