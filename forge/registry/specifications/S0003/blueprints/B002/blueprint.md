# B002: TMDB/JustWatch UK Streaming Schedule Integration

## 1. OBJECTIVE
- INTENT: Close the gap on S0003 by adding TMDB UK streaming availability to the schedule, complementing TVMaze's broadcast listings.
- GOAL: The `/schedule` view successfully queries and displays both broadcast and streaming episode drops based on the user's active UK subscriptions, with zero duplicate show cards.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
The system introduces a new `TmdbScheduleAdapter` in the effectful shell implementing the `MetadataProvider` trait. This adapter maps TMDB's `/discover/tv` endpoint to our internal `ScheduleItem` DTOs. A new pure function in the core engine will merge the TVMaze and TMDB streams, deduplicating them using external IDs (or title heuristics) while favoring TMDB for metadata and TVMaze for exact broadcast times. The Axum backend endpoint `/api/v1/schedule` will fetch both sources concurrently, merge them via the pure core, and return a unified schedule to the Leptos UI, which will implement skeleton loaders for on-demand fetch latency.

### 2.2 Interface Contracts (RE-29)
- `ScheduleAggregator`: `async fn fetch_unified_schedule(subscriptions: &[Provider]) -> Result<Vec<ScheduleItem>, Error>`
- `ScheduleMerger` (Pure): `fn merge_schedules(tvmaze: Vec<ScheduleItem>, tmdb: Vec<ScheduleItem>) -> Vec<ScheduleItem>`

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- TMDB API Boundary: Trait: `MetadataProvider` | Real impl: `crates/engine/src/shell/tmdb_adapter.rs` | Test double: `crates/engine/src/shell/mock_provider.rs`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82)
- `TmdbScheduleAdapter`: Mount point: `Axum App State` | Route: `GET /api/v1/schedule` | Trigger: User navigating to `/schedule` UI view or refreshing.
- Skeleton UI: Mount point: `Leptos <ScheduleGrid />` | Route: `/schedule` | Trigger: `Resource` loading state.

### 2.5 Hyrum's Law Awareness
- TVMaze exact broadcast times are assumed to be strictly more accurate than TMDB's daily release window. Downstream clients (e.g. native alerts) will rely on the merged time.

### 2.6 External Dependencies (RE-35)
- No new external dependencies required (using existing `reqwest`, `serde_json`).

## 3. BDD SCENARIOS (RE-20)

### 3.1 Edge Case Catalog
- [Merge Conflict Resolution]: GIVEN a show scheduled on BBC iPlayer (TVMaze) and iPlayer Streaming (TMDB), WHEN fetching the unified schedule, THEN a single card SHALL be returned containing the TVMaze broadcast time and the TMDB hi-res poster.
- [Missing Watch Provider]: GIVEN a user subscribed ONLY to Apple TV+, WHEN TMDB `/discover/tv` is queried, THEN it SHALL include `with_watch_providers=2` (Apple TV+ UK ID).
- [Rate Limit Handling]: GIVEN TMDB returns HTTP 429, WHEN fetching the schedule, THEN the system SHALL gracefully return the cached TVMaze schedule and display a non-intrusive error toast in the UI.

### 3.2 Provable Properties (Invariants)
- P-1 (Deduplication Guarantee): The merged output SHALL NEVER contain two `ScheduleItem` records with the same normalized title dropping on the same day.
- P-2 (Metadata Hierarchy): If a record exists in both TVMaze and TMDB, the resulting merged `ScheduleItem` SHALL strictly inherit its image assets and overview from TMDB.

## 4. SUCCESS CRITERIA
- `GET /api/v1/schedule` successfully merges TMDB and TVMaze data with zero duplicates.
- The Leptos UI renders skeleton loaders gracefully during on-demand fetches.
- Mutation testing passes cleanly for the pure core merge logic.
