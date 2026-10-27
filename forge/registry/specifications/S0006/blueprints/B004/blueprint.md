# B004: Unified Catalog Data Telemetry & Header Popover Repair

## 1. OBJECTIVE
- INTENT: Satisfy Specification S0006 by consolidating seasons and episodes into the unified Lane 2 Catalog Data pipeline with synchronized Lane 1 on-demand counters, repairing the header status popover CSS anchoring, extending hover/focus to the entire status pill, and restoring the native summary tooltip.
- GOAL: Consolidate metadata, seasons, and episodes into a single Catalog Data pipeline in `CoordinatorTelemetry` incremented by both Lane 1 and Lane 2; anchor `.telemetry-card` right-aligned with `position: relative` on `.ambient-dot-indicator` and `.status-pill-inner`; eliminate the premature mouse dismissal gap; and restore native `title` tooltip on the status pill.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The blueprint decomposes the fix into 2 focused vertical slices respecting single responsibility (<500 lines per file per RE-28):
- T01: Unified Lane 2 Catalog Data Telemetry & Coordinator Status Consolidation (`crates/backend/src/worker/lanes.rs`, `crates/backend/src/worker/telemetry.rs`, `crates/backend/src/worker/coordinator.rs`): Consolidates metadata, seasons, and episodes into a unified Catalog Data pipeline. When Lane 2 background sweep or Lane 1 on-demand hydration processes a show, both update the single Catalog Data processed counter. Retires misleading dormant "Episodes" status from the 60s summary log and `CatalogStatusResponse`.
- T02: Header Ambient Status Relative Popover, CSS Alignment & Native Tooltip Restoration (`crates/frontend/src/components/header/status.rs`, `crates/frontend/src/components/header/tri_dot.rs`, `crates/frontend/style/main.css`): Styles `.ambient-dot-indicator` with `position: relative`, positions `.telemetry-card` right-aligned (`right: 0; left: auto; top: calc(100% + 0.5rem);`), adds an invisible hover bridge to eliminate premature mouse dismissal, expands hover listeners to the entire `.status-pill-inner`, restores native `title` summary on the pill, and formats 2 active telemetry pipelines ("Catalog Data" reporting shows with metadata and episodes, and "Poster Cache").

### 2.2 Interface Contracts (RE-29)
- `CoordinatorTelemetry` Telemetry Streams (`crates/backend/src/worker/telemetry.rs`):
  - `pub struct CoordinatorTelemetry { pub catalog: LaneTelemetry, pub images: LaneTelemetry, ... }`
  - `pub fn get_telemetry(&self) -> Vec<WorkerLaneStatus>` returning 2 active lanes: `[Catalog Data, Images]` (or 3 with synchronized episodes if backwards compatibility requires).
- Telemetry Pipeline View (`crates/frontend/src/components/header/tri_dot.rs`):
  - `pub fn compute_pipeline_views(overall_dot_class: &str, catalog: Option<&CatalogStatusResponse>) -> [PipelineView; 2]`
  - Pipeline 0: Name: "Catalog Data", Dot: based on catalog worker/syncing, State: active/idle/offline, Numbers: detailed shows and episodes out of total shows.
  - Pipeline 1: Name: "Poster Cache", Dot: based on poster worker/syncing, State: active/idle/offline, Numbers: cached images out of total images.

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- Database I/O: Trait: `CatalogStore`, `ShowDetailStore` | Real impl: `crates/engine/src/sqlite/` | Test double: `crates/engine/src/mock/`
- Worker Telemetry: Trait: `CoordinatorTelemetry` | Real impl: `crates/backend/src/worker/telemetry.rs` | Test double: In-memory mock telemetry

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- Worker Coordinator Ingestion Pipelines:
  - Parent Mount File: `crates/backend/src/worker/coordinator.rs` (mounted in `crates/backend/src/main.rs`)
  - Mount Point / Shell: Axum Background Runtime
  - Route / Command: Background worker loops
  - Call-Chain Trace: `Server Main -> WorkerCoordinator -> Lane 1 (Priority) + Lane 2 (Catalog Sweep) -> execute_hydration -> record_processed`
  - Event / Trigger: Dynamic priority channel dispatch or periodic catalog sweep.
- Header Ambient Status Indicator:
  - Parent Mount File: `crates/frontend/src/components/header/status.rs` (mounted in `crates/frontend/src/components/header.rs` and `crates/frontend/src/app.rs`)
  - Mount Point / Shell: Header navigation bar
  - Route / Command: Global UI Shell
  - Call-Chain Trace: `App Shell (app.rs) -> Header (header.rs) -> HeaderStatusIndicator -> AmbientStatusDot with Hover Telemetry Card`
  - Event / Trigger: Status poll every 5s or user hovering/focusing on `.status-pill-inner`.

### 2.5 Hyrum's Law Awareness
- Lane 1 on-demand hydration and Lane 2 sweep advance the same shared catalog counter.
- Hovering anywhere on `.status-pill-inner` opens the telemetry popover cleanly anchored to the right side of the pill.
- The popover includes an invisible pseudo-element bridge (`::before`) so moving the mouse down into the card does not trigger `mouseleave`.

### 2.6 External Dependencies (RE-35)
- Standard workspace dependencies (`leptos`, `tokio`, `sqlx`, `axum`). No new external libraries.

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Lane 1 and Lane 2 Counter Consolidation]: GIVEN Lane 1 priority hydration or Lane 2 background sweep processes a show WHEN `execute_hydration` completes THEN the unified Catalog Data processed counter SHALL increment by 1.
- [Header Popover Relative Anchoring]: GIVEN the application header WHEN the user hovers on `.status-pill-inner` THEN `.telemetry-card` SHALL render anchored at `right: 0; left: auto; top: calc(100% + 0.5rem)` relative to the pill.
- [No Dismissal Gap On Hover]: GIVEN the telemetry card is visible WHEN the user moves the mouse cursor from the status pill toward the card THEN the card SHALL remain open without disappearing.
- [Native Summary Tooltip Restoration]: GIVEN the header status indicator WHEN hovering over `.status-pill-inner` THEN the native HTML `title` attribute SHALL display the full sync summary text.
- [Dual Pipeline Telemetry Accuracy]: GIVEN catalog status from the backend WHEN rendering the hover popover THEN it SHALL display exactly 2 active pipelines ("Catalog Data" and "Poster Cache") with accurate percentage and pending counters.

### 3.2 Provable Properties (Invariants)
- P-1 (Unified Pipeline Invariant): Both on-demand priority hydration and background sweep MUST increment the identical Catalog Data telemetry stream.
- P-2 (Popover Containment Invariant): The telemetry popover MUST be styled with relative anchoring preventing off-screen detachment or far-left jumping.

## 4. SUCCESS CRITERIA
- Lane 1 and Lane 2 both advance the unified Catalog Data counter without separate dormant "Episodes: idle (0)" reporting.
- 60s summary log and `GET /api/v1/catalog/status` reflect true unified catalog progress.
- Hovering on the header status pill displays the right-aligned popover without premature dismissal.
- Native HTML `title` tooltip on `.status-pill-inner` displays summary text.
- All backend and frontend tests pass cleanly with zero Clippy warnings.
