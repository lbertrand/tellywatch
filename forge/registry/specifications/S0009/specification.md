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

### 2.3 Observable Presentation / Consumer Interface (RE-79)
- Event-driven: WHEN a delta sync cycle completes, the Leptos UI SHALL immediately update the "Last Synced" timestamp indicator in the header and trigger a toast notification summarizing updated titles.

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
