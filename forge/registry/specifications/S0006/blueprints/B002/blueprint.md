# B002: 3-Lane Worker Consolidation, Detail Flicker Elimination & Tri-Dot Header Telemetry

## 1. OBJECTIVE
- INTENT: Satisfy Specification S0006 by consolidating TMDB background synchronization into the 3-Lane Worker Coordinator, eliminating Show Detail page flickering via transition caching and bounded JIT hydration, and introducing a tri-dot header status component with comprehensive telemetry.
- GOAL: Retire legacy decoupled workers from `main.rs`, operate a single 3-Lane Coordinator with bounded concurrency (Lane 1: Priority/Delta; Lane 2: Catalog Sweep with 8 concurrent hydrations; Lane 3: Image Caching with 4 concurrent downloads), eliminate Show Detail 300ms refresh flickering, reduce per-batch logging noise to debug level with a single 60s summary, expose tri-metric status in `/api/v1/catalog/status`, and present a 3-dot telemetry indicator in the application header.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes the requirements into 5 atomic vertical slices respecting single responsibility (<500 lines per source file per RE-28):
- T01: Concurrent 3-Lane Worker Coordinator & Legacy Worker Retirement (`crates/backend/src/worker.rs`, `crates/backend/src/main.rs`, `crates/backend/src/state.rs`): Retires legacy S0004 prefetch and S0005 episode workers from `main.rs`. Re-architects `WorkerCoordinator` with bounded asynchronous concurrency per lane (Lane 1 dedicated priority preemption; Lane 2 multi-concurrency catalog hydrator using unified 1-call; Lane 3 multi-concurrency image cacher). Connects the priority queue channel (`state.priority_tx` and `state.priority_rx`) in `state.rs` and `main.rs`.
- T02: Show Detail JIT Hydration & Transition-Based Flicker Elimination (`crates/frontend/src/pages/show_detail.rs`, `crates/backend/src/routes/shows.rs`): Replaces the runaway 300ms polling storm. Employs Leptos `Transition` and state memoization so the hero and season views do not unmount and flash back to skeletons during background hydration. Implements exponential backoff (e.g. 500ms, 1s, 2s, max 3 attempts) and ceases polling when hydrated or 404.
- T03: Tri-Metric Worker Telemetry & 60s Periodic Summary Logging (`crates/shared/src/models/mod.rs`, `crates/backend/src/routes/catalog.rs`, `crates/backend/src/worker.rs`): Updates `CatalogStatusResponse` and `CatalogStats` in `crates/shared/src/models/` and `/api/v1/catalog/status` to expose truthful, per-lane worker states (`active`, `idle`, `throttled`, `error`) and metrics for Metadata, Images, and Episodes/Details. Replaces noisy per-batch logging with debug-level logging and a single unified 60s summary `info!` log.
- T04: 3-Dot Status Header Component & Settings Simplification (`crates/frontend/src/components/header/status.rs`, `crates/frontend/src/components/settings/page.rs`): Replaces the single status dot in `crates/frontend/src/components/header/status.rs` with 3 discrete status dots representing (1) Metadata, (2) Images, and (3) Episodes/Details. On hover, displays an accessible telemetry card with live worker status, counts, percentages, pending delta updates, and last sync timestamp. Cleans up `crates/frontend/src/components/settings/page.rs` to keep a clean "Re-sync Catalog" trigger without redundant progress bars, and removes dead `SyncFooter` and `HealthIndicator`.
- T05: Closed-Loop Assembly, Playwright E2E & Walkthrough Verification (`crates/frontend/src/app.rs`, `tests/e2e/interactive/user_journey.spec.ts`): Integrates all components in `app.rs` and `main.rs`, verifies the unbroken call-chain trace from cold launch through search, detail view rendering without flicker, 3-dot telemetry hover verification, and passes all test suites and Playwright E2E.

### 2.2 Interface Contracts (RE-29)
- `WorkerLaneStatus` DTO (`crates/shared/src/models/mod.rs`):
  - `pub struct WorkerLaneStatus { pub name: String, pub state: String, pub processed_count: u64, pub error_count: u64, pub is_throttled: bool }`
- `CatalogStatusResponse` DTO (`crates/shared/src/models/mod.rs`):
  - `pub worker_lanes: Vec<WorkerLaneStatus>`
- `WorkerCoordinator` Concurrency Builder (`crates/backend/src/worker.rs`):
  - `pub fn with_lane_concurrency(mut self, lane2_concurrency: usize, lane3_concurrency: usize) -> Self`
- `RichShowDetail` DTO Enhancement (`crates/shared/src/models/details.rs`):
  - `pub is_hydrated: bool`
  - `pub is_pending_hydration: bool`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `ShowDetailStore`, `CatalogStore`, `ImageCacheStore` | Real impl: `crates/engine/src/sqlite/` | Test double: `crates/engine/src/mock/`
- TMDB HTTP I/O: Trait: `RichShowHydrator` | Real impl: `crates/engine/src/tmdb/details.rs` | Test double: `crates/engine/src/tmdb/mock.rs`
- External OS Browser Dispatch: Trait: `BrowserLauncher` | Real impl: `crates/frontend/src/utils/browser.rs` | Test double: `crates/frontend/tests/mock_browser.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- 3-Dot Status Header Indicator:
  - Parent Mount File: `crates/frontend/src/components/header.rs`
  - Mount Point / Shell: Header row
  - Route / Command: Global UI Header
  - Call-Chain Trace: `App Shell (app.rs) -> Header (header.rs) -> HeaderStatusIndicator -> Tri-Dot Indicator with Hover Telemetry Card`
  - Event / Trigger: Periodic status poll every 5s or user hover.
  - Visual Mock Reference: Specification S0006 Section 2.3.
- Show Detail View Route:
  - Parent Mount File: `crates/frontend/src/app.rs`
  - Mount Point / Shell: Dynamic page route `#/shows/:id`
  - Route / Command: `#/shows/:id`
  - Call-Chain Trace: `App Shell (app.rs) -> ShowDetailPage (show_detail.rs) -> Transition (Hero + Seasons) -> GET /api/v1/shows/:id`
  - Event / Trigger: User clicks any show poster card across the app.
  - Visual Mock Reference: Specification S0006 Section 2.3.

### 2.5 Hyrum's Law Awareness
- Transition caching prevents unmounting existing hero content during background refresh.
- Ceasing polling on 404 or unavailable shows prevents infinite network request loops.
- Per-batch logs moved to debug level prevents terminal console flooding during background operations.

### 2.6 External Dependencies (RE-35)
- Standard library and existing workspace dependencies (`sqlx`, `reqwest`, `leptos`, `tokio`). No new external dependencies.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [3-Lane Coordinator Concurrency]: GIVEN the application boots, WHEN `WorkerCoordinator` runs, THEN it SHALL concurrently execute Lane 1 priority requests alongside Lane 2 catalog sweeps and Lane 3 image caching without blocking.
- [Detail Page Stable Transition]: GIVEN a user navigating to `#/shows/:id`, WHEN initial metadata loads, THEN the page SHALL remain stable without flickering or remounting skeletons during subsequent background hydration.
- [Bounded JIT Hydration Retries]: GIVEN an unhydrated show, WHEN hydrated via JIT priority queue, THEN the client SHALL perform at most 3 backoff polls before settling.
- [Tri-Dot Header Status Hover]: GIVEN the application header, WHEN rendered, THEN three discrete status dots representing Metadata, Images, and Episodes SHALL indicate live worker states and reveal detailed telemetry on hover.
- [Settings Simplified Sync Action]: GIVEN the Settings page, WHEN viewed, THEN it SHALL display a clean "Re-sync Catalog" trigger button without progress bars.

### 3.2 Provable Properties (Invariants)
- P-1 (Zero Flicker Invariant): Background hydration on `#/shows/:id` SHALL never unmount or replace rendered hero content with skeleton loaders.
- P-2 (Single Orchestrator Invariant): All TMDB catalog enrichment SHALL be coordinated exclusively through the 3-Lane `WorkerCoordinator`.
- P-3 (Bounded Polling Invariant): Client detail page polling SHALL not exceed 3 attempts per session for unhydrated shows.

## 4. SUCCESS CRITERIA
- Legacy workers retired from `main.rs`, replaced exclusively by the concurrent 3-Lane Coordinator.
- Detail page renders without flicker.
- Header displays 3 status dots with hover card.
- Per-batch log spam eliminated.
- Full Playwright E2E and all quality gates pass cleanly.
