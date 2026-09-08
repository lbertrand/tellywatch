# S0009: Incremental Delta Synchronization via TVMaze Updates API

## 1. STATEMENT OF INTENT
- INTENT: Provide low-bandwidth background delta synchronization using TVMaze's show updates API to reduce sync bandwidth and network overhead by ~90%.
- SCOPE: `sync_metadata` table, `TVMazeProvider` delta worker (`GET /updates/shows`), `/api/v1/sync/refresh` and `/api/v1/sync/status` REST API endpoints, and Leptos background sync indicator.
- GOAL: Periodically check Unix update timestamps from TVMaze and refresh only modified show records in SQLite instead of polling static catalog items.
- CLOSED LOOP (RE-79): Background timer or manual "Sync Now" button triggers delta sync -> Query TVMaze `/updates/shows` for changes since `tvmaze_last_sync_timestamp` -> Update modified show/episode records in SQLite -> Broadcast sync completion event to update Leptos sync badge and show data.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL persist the last successful sync Unix timestamp in `sync_metadata` key `tvmaze_last_sync_timestamp`.
- Event-driven: WHEN the periodic background sync worker executes, the engine SHALL query `GET /updates/shows` from TVMaze and filter show IDs modified after `tvmaze_last_sync_timestamp`.
- State-driven: WHILE processing delta show IDs, the engine SHALL fetch detail updates only for modified shows and update local SQLite records atomically.
- Unwanted: IF the updates API returns an HTTP error or payload corruption, the engine SHALL log a warning, preserve current database state, and retry on next scheduled interval.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the application boots, the engine SHALL initialize `sync_metadata` if missing and schedule the periodic background sync job (every 6 hours).
- Ubiquitous: The system SHALL provide persistent access via the settings menu to inspect sync history and manually trigger a "Sync Now" action.
- State-driven: WHILE synchronization is in progress, the UI SHALL display a pulsing sync icon and disable redundant manual sync triggers.
- Unwanted: IF the sync state timestamp becomes corrupted or out of range, the system SHALL provide a "Force Full Refresh" option in Settings to reset sync checkpoints safely.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability via a persistent sync status badge in the global navigation header.
- State-driven: WHILE no sync has ever occurred (Empty State), the system SHALL display a subtle gray "Not Synced" badge.
- State-driven: WHILE a delta sync cycle is actively processing in the background, the system SHALL display a pulsing or spinning icon next to the "Syncing..." text.
- Event-driven: WHEN the delta sync cycle completes successfully, the system SHALL update the badge to display the relative time (e.g., "Synced 2m ago") and trigger a transient toast notification with the update summary.
- Unwanted: IF the background sync fails (e.g. network timeout), the system SHALL display a red error icon on the badge and present a "Sync Failed - Retry" tooltip on hover.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and views the main dashboard.
2. Step 2 (Navigation): User observes the "Last Synced" badge in the global navigation header.
3. Step 3 (Initial Observation): User observes the relative time of the last sync.
4. Step 4 (Execution): User clicks the badge and selects "Sync Now".
5. Step 5 (Final Observation): User observes the badge transition to a pulsing "Syncing..." state, and shortly after, a toast notification appears confirming the number of shows updated via delta sync.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Targeted Delta Refresh]: GIVEN 50 tracked shows in database and only 2 updated on TVMaze in the last 24 hours, WHEN delta sync runs, THEN the engine SHALL issue network detail requests only for the 2 modified shows.
- [Corrupt Timestamp Recovery]: GIVEN a corrupt future timestamp in `sync_metadata`, WHEN user triggers "Force Full Refresh", THEN the engine SHALL reset timestamp to 0 and re-evaluate tracked shows.
- [Sync Error Preservation]: GIVEN TVMaze API down (503 Service Unavailable), WHEN scheduled sync runs, THEN existing show data SHALL remain untouched and status updated to "Sync Failed".

### 3.2 Provable Properties (Invariants)
- P-1 (Delta Sync Timestamp Monotonicity): `tvmaze_last_sync_timestamp` SHALL NEVER decrease across successful sync cycles.
- P-2 (Delta Update Atomicity): Each individual show update during delta sync SHALL be committed within an isolated SQLite transaction.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Full database wipe during delta sync.

### 4.2 Technical Constraints (RE-35)
- TVMaze `https://api.tvmaze.com/updates/shows` endpoint.
- Tokio asynchronous background timer tasks.

### 4.3 Architectural Rationale
- Selected Approach: Incremental timestamp-based delta polling from TVMaze updates feed combined with atomic per-show SQLite upserts.
- Alternatives Considered: Polling all tracked shows sequentially on every sync (discarded due to unnecessary network bandwidth and TMDB/TVMaze rate limits).
- Expected Consequences: Requires handling TVMaze show ID mapping to TMDB metadata records.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Delta sync updates modified shows while skipping unchanged entries.
- UI displays accurate "Last Synced" status and manual sync trigger functions smoothly.
- All quality gates pass cleanly.