# S0009: Incremental Delta Synchronization via TVMaze Updates API

## 1. STATEMENT OF INTENT
- INTENT: Provide low-bandwidth background delta synchronization using TVMaze's show updates API to reduce sync bandwidth and network overhead by ~90%.
- SCOPE: `sync_metadata` table, `TVMazeProvider` delta worker (`GET /updates/shows`), `/api/v1/sync/refresh` REST API endpoint, and Leptos background sync indicator.
- GOAL: Periodically check Unix update timestamps from TVMaze and refresh only modified show records in SQLite instead of polling static catalog items.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Delta Sync & Timestamp Tracking
- Ubiquitous: The engine SHALL persist the last successful sync Unix timestamp in `sync_metadata` key `tvmaze_last_sync_timestamp`.
- Event-driven: WHEN the periodic background sync worker executes, the engine SHALL query `GET /updates/shows` from TVMaze and filter show IDs modified after `tvmaze_last_sync_timestamp`.
- State-driven: WHILE processing delta show IDs, the engine SHALL fetch detail updates only for modified shows and update local SQLite records atomically.
- Unwanted: IF the updates API returns a HTTP error or payload corruption, the engine SHALL log a warning, preserve current database state, and retry on next scheduled interval.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Targeted Delta Refresh]: GIVEN 50 tracked shows in database and only 2 updated on TVMaze in the last 24 hours, WHEN delta sync runs, THEN the engine SHALL issue network detail requests only for the 2 modified shows.

### 3.2 Provable Properties (Invariants)
- P-1 (Delta Sync Timestamp Monotonicity): `tvmaze_last_sync_timestamp` SHALL NEVER decrease across sync cycles.

## 4. BOUNDARIES & CONSTRAINTS
- Non-Goal: Full database wipe during delta sync.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Delta sync updates modified shows while skipping unchanged entries.
- All quality gates pass cleanly.
