# S0013: Dual-Tier Google Drive OAuth 2.0 Cloud Backup & Full SQLite DB Recovery

## 1. STATEMENT OF INTENT
- INTENT: Protect both personal user state (`watchlist`, `user_watch_history`, `user_subscriptions`) and the full hydrated catalog database (`tellywatch.db` containing 238k+ shows and 6.8M+ episodes) against hardware loss or OS resets by implementing a dual-tier Google Drive OAuth 2.0 backup architecture (`drive.file` scope) without requiring the Google Drive desktop client and without placing live WAL-mode SQLite files under cloud file sync.
- SCOPE: Dual-tier backup DTOs (`UserBackupPayload`, `BackupWatchlistShow`, `BackupWatchedEpisode`, `BackupSubscriptionEntry`, `BackupRestoreSummary`, `DatabaseSnapshotResult`, `DatabaseRestoreSummary`, `GoogleDriveConfig`, `CloudBackupStatusResponse`) in `crates/shared`; `[google_drive]` configuration in `FsConfigStore` (`~/.tellywatch/tellywatch.toml`); SQLite transactional user-state export/import + online `VACUUM INTO` snapshot & `PRAGMA quick_check`-verified pool hot-swap (`UserBackupStore` / `SqliteEngine::replace_database_from_file`) in `crates/engine`; Google OAuth 2.0 loopback flow + Google Drive v3 multipart & resumable chunked upload/download (`CloudDriveProvider`); debounced 3-second mutation auto-sync + post-daily-sync full DB snapshot orchestration (`CloudBackupCoordinator`); REST endpoints (`/api/v1/backup/*`); Settings `"Cloud Backup & Sync (Google Drive)"` card in `crates/frontend`; and mocked OAuth/Drive unit, integration, and Playwright E2E tests.
- GOAL: Achieve zero lost episode clicks via ~400 KB debounced JSON syncs (`TellyWatch/tellywatch-backup.json`) every time user state changes, while also preserving full offline/laptop-replacement instant recovery of the 1.6 GB hydrated SQLite database via scheduled and on-demand gzipped `VACUUM INTO` snapshots (`TellyWatch/tellywatch.db.gz`) with automatic user-state overlay on restore.
- CLOSED LOOP (RE-79): User connects Google Drive in Settings via OAuth 2.0 -> clicks episodes and updates watchlist -> Tier 1 debounced sync uploads `TellyWatch/tellywatch-backup.json` within 3 seconds -> user triggers (or daily sync completes) Tier 2 full snapshot uploading gzipped `VACUUM INTO` database as `TellyWatch/tellywatch.db.gz` via Google Drive resumable chunked upload -> on a new machine, user clicks `"Restore Full Database from Google Drive"` -> TellyWatch downloads & verifies `tellywatch.db.gz`, hot-swaps the SQLite connection pool atomically, applies pending migrations, and overlays `tellywatch-backup.json` on top so both 238k+ cached shows and the user's latest clicks are immediately live.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The system SHALL implement a dual-tier Google Drive backup stored visibly under folder `TellyWatch/` (`drive.file` scope), comprising Tier 1 lightweight user-state JSON (`TellyWatch/tellywatch-backup.json`) and Tier 2 full gzipped SQLite snapshot (`TellyWatch/tellywatch.db.gz`).
- Ubiquitous: Tier 1 `UserBackupPayload` (`schema_version = 1`) SHALL export `user_subscriptions`, `watchlist` joined with minimal `shows` stubs (`show_id`, `title`, `original_title`, `poster_url`, `release_year`, `origin_country`, `original_network`, `added_at`), and `user_watch_history` (`season_number > 0`), without syncing volatile catalogs or secrets.
- Ubiquitous: The system SHALL store Google OAuth 2.0 credentials and sync metadata (`client_id`, `client_secret`, `refresh_token`, `account_email`, `drive_folder_id`, `drive_user_file_id`, `drive_db_file_id`, `last_user_synced_at`, `last_db_synced_at`, `last_db_snapshot_bytes`, `auto_sync_enabled`, `daily_db_snapshot_enabled`) locally inside `~/.tellywatch/tellywatch.toml` via `ConfigStore`.
- Event-driven: WHEN the user requests `GET /api/v1/backup/google/auth-url`, the backend SHALL generate an OAuth 2.0 authorization URL targeting `https://accounts.google.com/o/oauth2/v2/auth` with scopes `https://www.googleapis.com/auth/drive.file` and `https://www.googleapis.com/auth/userinfo.email`, `access_type=offline`, `prompt=consent`, a random CSRF `state` token, and dynamic localhost callback URL `http://127.0.0.1:{port}/api/v1/backup/google/callback`.
- Event-driven: WHEN Google redirects to `GET /api/v1/backup/google/callback` with a valid authorization `code` and matching CSRF `state`, the backend SHALL exchange the code for `access_token` and `refresh_token`, resolve the connected Google `account_email`, persist OAuth credentials via `ConfigStore`, and return an HTML completion page redirecting back to TellyWatch Settings.
- Event-driven: WHEN any watchlist mutation (`POST /api/v1/watchlist`, `DELETE /api/v1/watchlist/:id`), watch-state mutation (`POST /api/v1/watch/*`, `DELETE /api/v1/watch/*`), or UK subscription update (`POST /api/v1/config/subscriptions`) commits locally and Google Drive auto-sync is enabled, `CloudBackupCoordinator` SHALL debounce for a 3-second quiet window and upload Tier 1 `TellyWatch/tellywatch-backup.json` non-blockingly.
- Event-driven: WHEN additional mutations arrive within the 3-second debounce window, `CloudBackupCoordinator` SHALL reset the quiet timer and coalesce rapid edits into one Tier 1 Drive upload.
- Event-driven: WHEN creating a Tier 2 full database backup (`POST /api/v1/backup/db/sync` or automatic daily snapshot after `DailySyncService`), `SqliteEngine` SHALL execute `VACUUM INTO` into a temporary file, compress it cleanly via streaming `flate2` Gzip to a temporary `.db.gz` file without buffering the entire compressed file in RAM, and upload it to `TellyWatch/tellywatch-db` (`TellyWatch/tellywatch.db.gz`) via Google Drive REST v3 resumable chunked upload (`uploadType=resumable`).
- Event-driven: WHEN the user invokes `POST /api/v1/backup/restore` ("Restore User Data Only"), the system SHALL download `TellyWatch/tellywatch-backup.json`, validate `schema_version == 1`, restore `user_subscriptions`, upsert `shows`/`seasons`/`episodes` placeholder stubs alongside `watchlist` and `user_watch_history` inside a single SQLite transaction, and enqueue unhydrated watchlist shows into `tmdb_jobs` at priority `100`.
- Event-driven: WHEN the user invokes `POST /api/v1/backup/db/restore` ("Restore Full Database"), the system SHALL pause background workers cleanly, stream and gunzip `TellyWatch/tellywatch.db.gz` to a staging file beside `tellywatch.db`, validate it via SQLite `PRAGMA quick_check`, atomically replace the live SQLite database and clean stale `-wal`/`-shm` files, re-open the `SqliteEngine` connection pool (`replace_database_from_file`), run pending embedded migrations, re-seed missing FTS/indexes as needed, and automatically overlay Tier 1 `TellyWatch/tellywatch-backup.json` on top before resuming workers.
- Event-driven: WHEN the user invokes `POST /api/v1/backup/google/disconnect`, the system SHALL clear stored OAuth tokens, email, and cached Drive file IDs from `~/.tellywatch/tellywatch.toml` without modifying local database state or deleting existing Drive backup files.

### 2.2 Operational Lifecycle (RE-80)
- State-driven: WHILE `refresh_token` is configured and valid, `CloudDriveProvider` SHALL refresh expired short-lived Google OAuth access tokens transparently before Tier 1 or Tier 2 Drive API calls.
- State-driven: WHILE `tellywatch.db` operates normally in WAL mode with concurrent worker writes, Tier 2 snapshots SHALL execute strictly against a temporary `VACUUM INTO` copy and SHALL NEVER expose live `-wal`/`-shm` files to external sync.
- Unwanted: IF `PRAGMA quick_check` fails, gunzip fails, or checksum/download aborts during `POST /api/v1/backup/db/restore`, the system SHALL abort restore cleanly, delete staging files, and leave the existing local `tellywatch.db` and active pool untouched.
- Unwanted: IF Google OAuth refresh fails with `invalid_grant` or permanent HTTP `401`/`403`, the system SHALL preserve all local SQLite data, surface a reconnect-required status in `CloudBackupStatusResponse.last_error`, and halt automated uploads until the user reconnects.
- Unwanted: IF Google Drive is unreachable or rate-limited during debounced Tier 1 sync or daily Tier 2 snapshot, local UI mutations and daily TMDB sync SHALL succeed without failing or blocking HTTP callers, recording recoverable error status in `/api/v1/backup/status`.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The Settings modal SHALL render a `"Cloud Backup & Sync (Google Drive)"` section displaying connection status (`Disconnected` / `Connected as <email>` / `Syncing User Data...` / `Backing Up Full DB...` / `Restoring...` / `Error`), OAuth Client ID and Client Secret inputs, auto-sync & daily full-DB snapshot toggles, separate `"Last Synced"` timestamps & sizes for User Data (`tellywatch-backup.json`) and Full Database (`tellywatch.db.gz`), and explicit action buttons for `"Sync User Data Now"`, `"Restore User Data"`, `"Backup Full DB Now"`, `"Restore Full DB"`, and `"Disconnect"`.
- State-driven: WHILE any Tier 1 sync, Tier 2 DB snapshot upload, or restore operation is running, the Settings UI SHALL show live progress status and disable conflicting backup/restore buttons cleanly.
- State-driven: WHILE either `"Restore User Data"` or `"Restore Full DB"` is initiated, the Settings UI SHALL require an explicit confirmation prompt clarifying whether only user lists/history or the entire local database will be replaced.
- Ubiquitous: The `"Cloud Backup & Sync (Google Drive)"` section in Settings SHALL conform to the following observable layout:

```text
+-------------------------------------------------------------------------------+
| CLOUD BACKUP & SYNC (GOOGLE DRIVE)                                            |
| Status: (●) Connected as user@gmail.com • Folder: My Drive / TellyWatch       |
|                                                                               |
| Google OAuth Client ID:     [ 123456-abc.apps.googleusercontent.com ]         |
| Google OAuth Client Secret: [ •••••••••••••••••••••• ]                        |
| [v] Tier 1: Auto-sync watchlist & watch history (tellywatch-backup.json, 3s)  |
|     Last synced: 2026-11-18 21:20 UTC • 381 shows, 16,944 episodes (~180 KB)  |
| [v] Tier 2: Daily full SQLite DB snapshot (tellywatch.db.gz)                  |
|     Last snapshot: 2026-11-18 04:15 UTC • 412 MB compressed                   |
|                                                                               |
| [ Sync User Data Now ]  [ Backup Full DB Now ]                                |
| [ Restore User Data... ]  [ Restore Full DB... ]  [ Disconnect ]              |
+-------------------------------------------------------------------------------+
```

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Open Settings -> configure Google OAuth Client ID & Secret -> click `"Connect Google Drive"` -> authorize via loopback callback -> confirm `"Connected as ..."` status.
2. Add a show to Watchlist and mark episodes watched -> within 3 seconds, Tier 1 auto-sync updates `TellyWatch/tellywatch-backup.json` and updates the Tier 1 status timestamp and counts.
3. Click `"Backup Full DB Now"` -> `VACUUM INTO` + Gzip streams `TellyWatch/tellywatch.db.gz` via resumable upload -> Settings shows compressed size and Tier 2 timestamp.
4. Simulate fresh install / database wipe -> open Settings -> click `"Restore Full DB..."` -> TellyWatch downloads & verifies `tellywatch.db.gz`, hot-swaps the SQLite pool, restores 100% of cached metadata + episodes, and automatically overlays `tellywatch-backup.json` so even post-snapshot clicks are preserved.
5. Also verify `"Restore User Data..."` on a blank DB creates placeholder stubs transactionally and enqueues watchlist shows at Priority `100` in `tmdb_jobs`.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- **Resumable chunked upload for multi-hundred-MB `tellywatch.db.gz`**: GIVEN a compressed snapshot larger than one HTTP chunk WHEN uploaded via Google Drive resumable session THEN fixed-size chunks stream sequentially from disk with bounded memory (<32 MB buffer) and resume cleanly on chunk confirmation (`308 Resume Incomplete` / `200 OK`).
- **Staged swap rollback on corrupt DB download**: GIVEN a truncated or corrupted `.db.gz` download WHEN `POST /api/v1/backup/db/restore` validates gunzip or `PRAGMA quick_check` THEN it aborts before closing or replacing the live `SqliteEngine` pool and leaves the user's running DB intact.
- **Tier 2 snapshot + Tier 1 overlay temporal gap**: GIVEN a Tier 2 snapshot taken at `T0` and two episodes marked watched at `T1 > T0` synced only to Tier 1 JSON WHEN `"Restore Full DB"` executes THEN restored DB loads `T0` catalog state and immediately overlays `tellywatch-backup.json` from `T1`, preserving both episodes as watched.
- **Online `VACUUM INTO` while workers write**: GIVEN active concurrent writes on WAL-mode `tellywatch.db` WHEN `export_full_database_snapshot` runs THEN `VACUUM INTO` produces a self-contained single-file non-WAL SQLite snapshot without corrupting live WAL state.
- **Foreign-key safe Tier 1 restore on blank DB**: GIVEN empty `shows`/`seasons`/`episodes` tables WHEN `import_user_backup` runs THEN placeholder stubs satisfy foreign keys in one transaction and queue shows at Priority `100`.
- **OAuth CSRF state mismatch**: GIVEN tampered/expired `state` on `/api/v1/backup/google/callback` THEN backend rejects with `400 Bad Request`.

### 3.2 Provable Properties (Invariants)
- **P-1 (Zero Live WAL Corruption)**: Google Drive only receives complete Tier 1 JSON uploads or completed `VACUUM INTO` + Gzip Tier 2 snapshots; live `tellywatch.db`, `-wal`, and `-shm` files are never uploaded or locked externally.
- **P-2 (Atomic Staged DB Hot-Swap)**: Live `tellywatch.db` is replaced only after gzip decompression succeeds and `PRAGMA quick_check` returns `ok` on the staged `.db` file.
- **P-3 (Full State + Latest Click Convergence)**: Restoring Tier 2 `tellywatch.db.gz` always finishes by applying Tier 1 `tellywatch-backup.json`, ensuring newer watchlist/watch-history edits are never regressed by an older full DB snapshot.
- **P-4 (Zero Secret Exfiltration)**: Neither `tellywatch-backup.json` nor `tellywatch.db.gz` includes `tmdb_api_key` or OAuth `client_secret`/`refresh_token` (which live strictly in `~/.tellywatch/tellywatch.toml`).
- **P-5 (Bounded Debounce & Memory)**: Rapid UI clicks coalesce into at most one Tier 1 upload per 3-second quiet window, and Tier 2 Gzip/resumable upload runs with bounded streaming buffers.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Binary delta-syncing individual SQLite pages (Litestream/rqlite style) across proprietary storage protocols.
- Non-Goal: Multi-device real-time conflict merging across simultaneous sessions beyond Tier 2 + Tier 1 overlay restore.
- Non-Goal: Shipping hard-coded/shared Google OAuth secrets inside the open-source binary.
- Non-Goal: Non-Google cloud providers in `S0013` (extensible later via `CloudDriveProvider`).

### 4.2 Technical Constraints (RE-35)
- Zero new Cargo crate dependencies: uses existing `flate2` (for Gzip streaming), `reqwest` (multipart + `Content-Range` resumable PUT chunks), `sqlx`, `tokio`, `serde`, `toml`, and `uuid`.
- `VACUUM INTO` temporary file must reside on a writable temp directory (preferring same parent directory or OS temp dir with adequate space) and must always be cleaned up after Gzip compression or on error.
- Pool replacement on `SqliteEngine` must coordinate cleanly with `WorkerCoordinator` pause/resume and `ServerState` shared `Arc<RwLock<Option<Pool<Sqlite>>>>` so in-flight HTTP handlers do not hit closed-pool races.

### 4.3 Architectural Rationale
- Selected Approach: Dual-tier Google Drive sync combining instantaneous 3s-debounced Tier 1 JSON (`tellywatch-backup.json`) for zero-loss watch tracking with daily/on-demand Tier 2 `VACUUM INTO` gzipped SQLite (`tellywatch.db.gz`) for zero-rehydration disaster recovery.
- Alternatives Considered:
  - Tier 1 JSON only (rejected by user because losing 237k hydrated shows and 6.86M episodes takes days to re-fetch from TMDB).
  - Tier 2 Full DB only (rejected on its own because compressing & uploading ~400 MB on every single episode click is slow and battery-intensive).

## 5. TECHNICAL DEVIATIONS
- None.

## 6. SUCCESS CRITERIA
- Tier 1 auto-sync uploads `TellyWatch/tellywatch-backup.json` within 3 seconds of quiet after watchlist/episode/subscription edits.
- Tier 2 creates `VACUUM INTO` + Gzip `TellyWatch/tellywatch.db.gz` without blocking WAL writes and restores atomically with `PRAGMA quick_check` verification + Tier 1 overlay.
- All quality gates (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p frontend --target wasm32-unknown-unknown -- -D warnings`, `cargo test --workspace`, `trunk build`, and Playwright E2E tests) pass against local mock OAuth/Drive servers.
