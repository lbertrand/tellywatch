# B001: Dual-Tier Google Drive OAuth 2.0 Cloud Backup & Full SQLite DB Recovery

## 1. OBJECTIVE
- INTENT: Architect and wire a dual-tier Google Drive OAuth 2.0 backup and recovery system combining instant debounced Tier 1 user-state JSON sync (`TellyWatch/tellywatch-backup.json`) with scheduled/on-demand Tier 2 gzipped SQLite `VACUUM INTO` snapshots (`TellyWatch/tellywatch.db.gz`) and atomic connection-pool hot-swap restoration.
- GOAL: Export/restore user lists cleanly without WAL corruption, stream large compressed SQLite snapshots via Google Drive resumable chunked uploads (`Content-Range`) with bounded memory, hot-swap `SqliteEngine` safely after `PRAGMA quick_check` + Tier 1 overlay, and verify the entire flow hermetically against mock HTTP servers and Playwright E2E.

## 2. TECHNICAL DESIGN (RE-28, RE-29)

### 2.1 Architecture Overview
```mermaid
flowchart LR
    subgraph Frontend["crates/frontend (Settings)"]
        UI["CloudBackupSection<br/>(OAuth, Auto-Sync, User Sync/Restore, Full DB Sync/Restore)"]
    end
    subgraph Backend["crates/backend"]
        Hooks["Mutation Routes<br/>(/watchlist, /watch/*, /config/subscriptions)"] -->|notify_dirty| Coord["CloudBackupCoordinator<br/>(3s Tier-1 Debounce + Single-Flight Sync/Restore Lock)"]
        Daily["DailySyncService<br/>(post-sync hook)"] -->|trigger Tier 2| Coord
        Api["Backup Routes<br/>(/api/v1/backup/*)"] --> Coord
        Api --> OAuth["Loopback OAuth Handler<br/>(/google/auth-url & /google/callback)"]
    end
    subgraph Engine["crates/engine"]
        Store["UserBackupStore (SqliteEngine)<br/>Tier 1 JSON Export/Import + Tier 2 VACUUM INTO & Hot-Swap"]
        Cfg["ConfigStore (FsConfigStore)<br/>[google_drive] in tellywatch.toml"]
        Drive["CloudDriveProvider (GoogleDriveClient)<br/>OAuth Refresh + Multipart JSON + Resumable Chunked Binary"]
    end
    UI --> Api
    Coord --> Store
    Coord --> Drive
    OAuth --> Cfg
    Drive --> Cfg
    Drive <-->|HTTPS drive.file| GDrive["Google Drive<br/>TellyWatch/tellywatch-backup.json<br/>TellyWatch/tellywatch.db.gz"]
```

- **`crates/shared`**:
  - `src/models/backup.rs`: `USER_BACKUP_SCHEMA_VERSION`, `UserBackupPayload`, `BackupWatchlistShow`, `BackupWatchedEpisode`, `BackupSubscriptionEntry`, `BackupRestoreSummary`, `DatabaseSnapshotSummary`, `DatabaseRestoreSummary`, `GoogleDriveConfigSummary`, `GoogleDriveConfigUpdateRequest`, `CloudBackupSyncState`, `CloudBackupStatusResponse`.
- **`crates/engine`**:
  - `src/config/fs.rs` & `src/traits/mod.rs`: `GoogleDriveConfig` stored under `TellywatchConfig.google_drive` (`[google_drive]` in `~/.tellywatch/tellywatch.toml`) tracking OAuth client/refresh credentials, cached folder/file IDs for both files, last sync timestamps, compressed DB byte size, and toggles (`auto_sync_enabled`, `daily_db_snapshot_enabled`).
  - `src/traits/backup.rs`: Async traits `UserBackupStore` (Tier 1 JSON export/import + Tier 2 `export_full_database_snapshot` + `replace_database_from_file`) and `CloudDriveProvider` (OAuth URL/exchange/refresh/email + named file multipart JSON & resumable chunked binary upload/download).
  - `src/sqlite/backup.rs`: Implements `UserBackupStore` on `SqliteEngine`:
    - `export_user_backup` / `import_user_backup`: Single-transaction FK-safe stub upsert + watchlist/watch-history/subscription restore + Priority `100` `tmdb_jobs` queue.
    - `export_full_database_snapshot`: Runs `VACUUM INTO ?` into a temp path, streams through `flate2::write::GzEncoder` to a staging `.db.gz` file on disk, and returns file path + uncompressed/compressed byte counts.
    - `replace_database_from_file`: Streams `flate2::read::GzDecoder` into a sibling staging `.db.restore` file, opens a temporary read-only `SqlitePool` to verify `PRAGMA quick_check` == `"ok"` (plus schema presence check), acquires `SqliteEngine.pool` write guard, closes old pool, atomically renames staging file over `db_path` (clearing stale `-wal`/`-shm`), creates a fresh WAL-configured pool via `SqliteEngine::initialize()`, and runs `SqliteMigrator::run`.
  - `src/cloud/google_drive.rs`: Implements `CloudDriveProvider` (`GoogleDriveClient`) with configurable endpoints, supporting multipart upload/download for `tellywatch-backup.json` and Google Drive REST v3 Resumable Upload (`POST /upload/drive/v3/files?uploadType=resumable` -> 8 MiB `PUT` chunks with `Content-Range` -> `200 OK`) for `tellywatch.db.gz`.
  - `src/mock/`: Implements mock `UserBackupStore`, `CloudDriveProvider`, and `ConfigStore` support.
- **`crates/backend`**:
  - `src/worker/backup_sync.rs`: `CloudBackupCoordinator` managing single-flight locking, 3-second Tier 1 debounce, Tier 2 snapshot & restore orchestration (temporarily pausing `WorkerCoordinator` during atomic `replace_database_from_file` and overlaying Tier 1 `tellywatch-backup.json` afterwards), OAuth CSRF state cache, and status projection.
  - `src/worker/daily_sync.rs`: Triggers Tier 2 daily snapshot after daily sync completes when `daily_db_snapshot_enabled` is true.
  - `src/routes/backup.rs` & `src/routes/{watchlist,shows,subscriptions}.rs`: Mounts `/api/v1/backup/*` routes (Tier 1 + Tier 2 endpoints) and notifies `CloudBackupCoordinator` on user mutations.
- **`crates/frontend`**:
  - `src/components/settings/cloud_backup.rs` & `src/components/settings/view.rs`: Renders Tier 1 & Tier 2 status/timestamps/sizes, OAuth inputs/buttons, auto-sync + daily snapshot checkboxes, `"Sync User Data Now"`, `"Backup Full DB Now"`, and two-step confirmations for `"Restore User Data"` and `"Restore Full DB"`.

### 2.2 Interface Contracts (RE-29)
```rust
// crates/shared/src/models/backup.rs
pub const USER_BACKUP_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum CloudBackupSyncState {
    #[default]
    Disconnected,
    Idle,
    PendingDebounce,
    SyncingUserData,
    BackingUpDatabase,
    RestoringUserData,
    RestoringDatabase,
    Error,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DatabaseSnapshotSummary {
    pub raw_db_bytes: u64,
    pub compressed_bytes: u64,
    pub file_id: String,
    pub synced_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DatabaseRestoreSummary {
    pub compressed_bytes: u64,
    pub restored_db_bytes: u64,
    pub overlay_applied: bool,
    pub user_overlay_summary: Option<BackupRestoreSummary>,
}

// crates/engine/src/traits/backup.rs
pub struct SnapshotExportArtifact {
    pub temp_dir: tempfile::TempDir,
    pub gzip_path: PathBuf,
    pub raw_db_bytes: u64,
    pub compressed_bytes: u64,
}

#[async_trait]
pub trait UserBackupStore: Send + Sync {
    async fn export_user_backup(&self) -> Result<UserBackupPayload, EngineError>;
    async fn import_user_backup(
        &self,
        payload: &UserBackupPayload,
    ) -> Result<BackupRestoreSummary, EngineError>;
    async fn export_full_database_snapshot(&self) -> Result<SnapshotExportArtifact, EngineError>;
    async fn replace_database_from_gzip(&self, gzip_path: &Path) -> Result<u64, EngineError>;
}

#[async_trait]
pub trait CloudDriveProvider: Send + Sync {
    fn build_authorization_url(&self, client_id: &str, redirect_uri: &str, state: &str) -> String;
    async fn exchange_authorization_code(
        &self,
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
    ) -> Result<GoogleOAuthTokens, EngineError>;
    async fn refresh_access_token(
        &self,
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
    ) -> Result<GoogleOAuthTokens, EngineError>;
    async fn fetch_account_email(&self, access_token: &str) -> Result<Option<String>, EngineError>;
    async fn upload_json_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        payload_json: &str,
    ) -> Result<DriveFileHandle, EngineError>;
    async fn download_json_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
    ) -> Result<Option<(DriveFileHandle, String)>, EngineError>;
    async fn upload_resumable_binary_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        mime_type: &str,
        source_path: &Path,
    ) -> Result<DriveFileHandle, EngineError>;
    async fn download_binary_file_to_path(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        dest_path: &Path,
    ) -> Result<Option<(DriveFileHandle, u64)>, EngineError>;
}
```

### 2.3 I/O Boundary & Trait Abstractions (RE-28, RE-26)
- **Backup & Pool Swap Store**: Trait: `UserBackupStore` | Real impl: `crates/engine/src/sqlite/backup.rs` | Test double: `crates/engine/src/mock/` (`MockStorageEngine`)
- **Cloud Drive Client**: Trait: `CloudDriveProvider` | Real impl: `crates/engine/src/cloud/google_drive.rs` (`GoogleDriveClient` with configurable OAuth/API URLs & configurable upload chunk size for fast tests) | Test double: `crates/engine/src/mock/` + local mock Axum HTTP server
- **Config Storage**: Trait: `ConfigStore` | Real impl: `crates/engine/src/config/fs.rs` | Test double: `MockConfigStore`

### 2.4 Integration, Mounting & Routing Architecture (RE-81, RE-82, RE-83, RE-84)
- **Routes**:
  - `GET /api/v1/backup/status` -> returns `CloudBackupStatusResponse` (connection, Tier 1 & Tier 2 timestamps/sizes, counts, errors).
  - `POST /api/v1/backup/config` -> updates OAuth `client_id`, `client_secret`, `auto_sync_enabled`, `daily_db_snapshot_enabled`.
  - `GET /api/v1/backup/google/auth-url` & `GET /api/v1/backup/google/callback` -> loopback OAuth 2.0 flow.
  - `POST /api/v1/backup/google/disconnect` -> clears stored tokens cleanly.
  - `POST /api/v1/backup/sync` & `POST /api/v1/backup/restore` -> Tier 1 immediate user-state sync & restore.
  - `POST /api/v1/backup/db/sync` & `POST /api/v1/backup/db/restore` -> Tier 2 `VACUUM INTO` gzipped DB upload & verified hot-swap + Tier 1 overlay restore.
- **Worker Coordination During Pool Swap**:
  - Add pause/quiesce coordination or swap-lock on `WorkerCoordinator` during `replace_database_from_gzip` so active hydration jobs pause cleanly before closing the old `SqlitePool` and resume on the newly swapped pool with updated `tmdb_jobs`.

### 2.5 Hyrum's Law Awareness & External Dependencies
- `TellywatchConfig.google_drive` uses `#[serde(default)]` for backwards compatibility with existing `~/.tellywatch/tellywatch.toml`.
- Uses only existing workspace dependencies (`flate2`, `reqwest`, `sqlx`, `tokio`, `serde`, `toml`, `uuid`).

## 3. BDD SCENARIOS (RE-20)
- GIVEN a populated WAL-mode `SqliteEngine` WHEN `export_full_database_snapshot` runs during concurrent writes and `replace_database_from_gzip` restores onto another `SqliteEngine` THEN `PRAGMA quick_check` passes, pool queries immediately reflect restored catalog/watchlist rows, and no stale `-wal` corruption occurs.
- GIVEN a Tier 2 snapshot from `T0` and newer Tier 1 user edits from `T1` WHEN `POST /api/v1/backup/db/restore` runs THEN restored DB preserves `T0` catalog tables plus all `T1` watchlist and watched episode additions.
- GIVEN `GoogleDriveClient` uploading a multi-chunk binary with configured 256 KB test chunk size against a local Axum mock server WHEN `upload_resumable_binary_file` executes THEN `308 Resume Incomplete` and final `200 OK` JSON response reassemble the exact compressed bytes cleanly.
- GIVEN corrupt `.db.gz` payload WHEN `replace_database_from_gzip` runs THEN error returns before swapping pools and original DB remains 100% functional.

## 4. SUCCESS CRITERIA
- Both Tier 1 instant JSON sync and Tier 2 full DB `VACUUM INTO` + Gzip snapshot/hot-swap restore pass unit, integration, and Playwright E2E tests cleanly.
