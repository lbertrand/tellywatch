use std::path::PathBuf;
use std::sync::Arc;

use engine::{generate_random_token, DriveFileHandle};
use shared::models::{
    BackupRestoreSummary, CloudBackupSyncState, DatabaseRestoreSummary, DatabaseSnapshotSummary,
    EngineError, UserBackupPayload, UserSyncResultResponse, DRIVE_DB_SNAPSHOT_FILE_NAME,
    DRIVE_USER_BACKUP_FILE_NAME, USER_BACKUP_SCHEMA_VERSION,
};
use tokio::sync::RwLock;

use super::backup_sync::{BackupRuntimeState, CloudBackupCoordinator};

struct ActiveStateGuard(Arc<RwLock<BackupRuntimeState>>);

impl ActiveStateGuard {
    async fn enter(runtime: &Arc<RwLock<BackupRuntimeState>>, state: CloudBackupSyncState) -> Self {
        runtime.write().await.active_state = Some(state);
        Self(runtime.clone())
    }

    async fn clear(self) {
        self.0.write().await.active_state = None;
        std::mem::forget(self);
    }
}

impl Drop for ActiveStateGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.0.try_write() {
            guard.active_state = None;
        }
    }
}

struct TempRestoreDirGuard(PathBuf);

impl Drop for TempRestoreDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn format_bytes(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1_073_741_824.0 {
        format!("{:.2} GB", b / 1_073_741_824.0)
    } else if b >= 1_048_576.0 {
        format!("{:.1} MB", b / 1_048_576.0)
    } else if b >= 1024.0 {
        format!("{:.1} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn epoch_now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn format_utc_now() -> String {
    engine::pure::daily_export::format_rfc3339(epoch_now_secs())
}

fn is_retryable_401(err: &EngineError) -> bool {
    err.to_string().to_ascii_lowercase().contains("http 401")
}

impl CloudBackupCoordinator {
    async fn run_backup_op<T, F>(
        &self,
        state: CloudBackupSyncState,
        op: &str,
        file_name: &str,
        fut: F,
        detail: impl FnOnce(&T) -> String,
    ) -> Result<T, EngineError>
    where
        F: std::future::Future<Output = Result<T, EngineError>>,
    {
        let _sync_guard = self.sync_lock.lock().await;
        let state_guard = ActiveStateGuard::enter(&self.runtime, state).await;
        let started = std::time::Instant::now();
        tracing::info!("{op} starting ({file_name})");

        let res = fut.await;
        state_guard.clear().await;
        let elapsed = started.elapsed().as_secs_f64();
        match &res {
            Ok(val) => {
                tracing::info!("{op} completed in {elapsed:.2}s: {}", detail(val));
                self.record_outcome_success().await;
            }
            Err(err) => {
                tracing::warn!("{op} failed after {elapsed:.2}s: {err}");
                self.record_outcome_error(err).await;
            }
        }
        res
    }

    /// Exports Tier 1 user data and uploads `TellyWatch/tellywatch-backup.json` to Google Drive.
    pub async fn sync_user_data_now(&self) -> Result<UserSyncResultResponse, EngineError> {
        self.run_backup_op(
            CloudBackupSyncState::SyncingUserData,
            "Google Drive Tier 1 sync",
            DRIVE_USER_BACKUP_FILE_NAME,
            self.sync_user_data_inner(),
            |s| {
                format!(
                    "{} shows, {} episodes ({})",
                    s.watchlist_shows,
                    s.watched_episodes,
                    format_bytes(s.payload_bytes),
                )
            },
        )
        .await
    }

    async fn sync_user_data_inner(&self) -> Result<UserSyncResultResponse, EngineError> {
        let mut cfg = self.require_connected_config().await?;
        let payload = self.backup_store.export_user_backup().await?;
        let show_count = payload.watchlist.len() as u64;
        let episode_count = payload.watched_episodes.len() as u64;
        let payload_json = serde_json::to_string(&payload).map_err(|e| {
            EngineError::DatabaseError(format!("Failed serializing user backup JSON: {e}"))
        })?;
        let payload_bytes = payload_json.len() as u64;

        let handle = self.upload_json_with_retry(&mut cfg, &payload_json).await?;

        let synced_at = format_utc_now();
        cfg.drive_folder_id = Some(handle.folder_id.clone());
        cfg.drive_user_file_id = Some(handle.file_id.clone());
        cfg.last_user_synced_at = Some(synced_at.clone());
        cfg.last_user_show_count = Some(show_count);
        cfg.last_user_episode_count = Some(episode_count);
        cfg.last_user_payload_bytes = Some(payload_bytes);

        self.config_store
            .set_google_drive_config(&cfg)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(UserSyncResultResponse {
            file_id: handle.file_id,
            synced_at,
            watchlist_shows: show_count,
            watched_episodes: episode_count,
            payload_bytes,
        })
    }

    async fn upload_json_with_retry(
        &self,
        cfg: &mut shared::models::GoogleDriveConfig,
        payload_json: &str,
    ) -> Result<DriveFileHandle, EngineError> {
        let token = self.ensure_access_token(cfg, false).await?;
        match self
            .drive_provider
            .upload_json_file(
                &token,
                cfg.drive_folder_id.as_deref(),
                cfg.drive_user_file_id.as_deref(),
                DRIVE_USER_BACKUP_FILE_NAME,
                payload_json,
            )
            .await
        {
            Ok(h) => Ok(h),
            Err(err) if is_retryable_401(&err) => {
                let fresh = self.ensure_access_token(cfg, true).await?;
                self.drive_provider
                    .upload_json_file(
                        &fresh,
                        cfg.drive_folder_id.as_deref(),
                        cfg.drive_user_file_id.as_deref(),
                        DRIVE_USER_BACKUP_FILE_NAME,
                        payload_json,
                    )
                    .await
            }
            Err(err) => Err(err),
        }
    }

    /// Downloads `TellyWatch/tellywatch-backup.json` from Drive and restores user state cleanly.
    pub async fn restore_user_data_now(&self) -> Result<BackupRestoreSummary, EngineError> {
        self.run_backup_op(
            CloudBackupSyncState::RestoringUserData,
            "Google Drive Tier 1 restore",
            DRIVE_USER_BACKUP_FILE_NAME,
            self.restore_user_data_inner(),
            |s| {
                format!(
                    "{} watchlist, {} episodes, {} subscriptions, {} queued for hydration",
                    s.restored_watchlist_shows,
                    s.restored_watched_episodes,
                    s.restored_subscriptions,
                    s.queued_hydration_shows,
                )
            },
        )
        .await
    }

    async fn restore_user_data_inner(&self) -> Result<BackupRestoreSummary, EngineError> {
        let mut cfg = self.require_connected_config().await?;
        let Some((handle, raw_json)) = self.download_json_with_retry(&mut cfg).await? else {
            return Err(EngineError::NotFound(format!(
                "No backup file ({DRIVE_USER_BACKUP_FILE_NAME}) found on Google Drive"
            )));
        };

        let payload: UserBackupPayload = serde_json::from_str(&raw_json).map_err(|e| {
            EngineError::DatabaseError(format!("Malformed backup JSON in Google Drive: {e}"))
        })?;
        if payload.schema_version != USER_BACKUP_SCHEMA_VERSION {
            return Err(EngineError::DatabaseError(format!(
                "Unsupported backup schema version {} (expected {})",
                payload.schema_version, USER_BACKUP_SCHEMA_VERSION
            )));
        }

        let summary = self.backup_store.import_user_backup(&payload).await?;
        self.invalidate_stats_cache().await;

        if !handle.folder_id.is_empty() {
            cfg.drive_folder_id = Some(handle.folder_id);
        }
        cfg.drive_user_file_id = Some(handle.file_id);
        cfg.last_user_synced_at = Some(format_utc_now());
        cfg.last_user_show_count = Some(payload.watchlist.len() as u64);
        cfg.last_user_episode_count = Some(payload.watched_episodes.len() as u64);
        cfg.last_user_payload_bytes = Some(raw_json.len() as u64);
        let _ = self.config_store.set_google_drive_config(&cfg).await;

        Ok(summary)
    }

    pub(crate) async fn download_json_with_retry(
        &self,
        cfg: &mut shared::models::GoogleDriveConfig,
    ) -> Result<Option<(DriveFileHandle, String)>, EngineError> {
        let token = self.ensure_access_token(cfg, false).await?;
        match self
            .drive_provider
            .download_json_file(
                &token,
                cfg.drive_folder_id.as_deref(),
                cfg.drive_user_file_id.as_deref(),
                DRIVE_USER_BACKUP_FILE_NAME,
            )
            .await
        {
            Ok(v) => Ok(v),
            Err(err) if is_retryable_401(&err) => {
                let fresh = self.ensure_access_token(cfg, true).await?;
                self.drive_provider
                    .download_json_file(
                        &fresh,
                        cfg.drive_folder_id.as_deref(),
                        cfg.drive_user_file_id.as_deref(),
                        DRIVE_USER_BACKUP_FILE_NAME,
                    )
                    .await
            }
            Err(err) => Err(err),
        }
    }

    /// Creates a Tier 2 online `VACUUM INTO` gzipped SQLite snapshot and uploads it via resumable Drive upload.
    pub async fn backup_full_database_now(&self) -> Result<DatabaseSnapshotSummary, EngineError> {
        self.run_backup_op(
            CloudBackupSyncState::BackingUpDatabase,
            "Google Drive Tier 2 full DB snapshot",
            DRIVE_DB_SNAPSHOT_FILE_NAME,
            self.backup_full_database_inner(),
            |s| {
                format!(
                    "{} compressed from {}",
                    format_bytes(s.compressed_bytes),
                    format_bytes(s.raw_db_bytes),
                )
            },
        )
        .await
    }

    async fn backup_full_database_inner(&self) -> Result<DatabaseSnapshotSummary, EngineError> {
        let mut cfg = self.require_connected_config().await?;
        let artifact = self.backup_store.export_full_database_snapshot().await?;
        tracing::info!(
            "Google Drive Tier 2 snapshot ready ({} -> {}); uploading to Drive...",
            format_bytes(artifact.raw_db_bytes),
            format_bytes(artifact.compressed_bytes),
        );

        let token = self.ensure_access_token(&mut cfg, false).await?;
        let handle = match self
            .drive_provider
            .upload_resumable_binary_file(
                &token,
                cfg.drive_folder_id.as_deref(),
                cfg.drive_db_file_id.as_deref(),
                DRIVE_DB_SNAPSHOT_FILE_NAME,
                "application/gzip",
                &artifact.gzip_path,
            )
            .await
        {
            Ok(h) => h,
            Err(err) if is_retryable_401(&err) => {
                let fresh = self.ensure_access_token(&mut cfg, true).await?;
                self.drive_provider
                    .upload_resumable_binary_file(
                        &fresh,
                        cfg.drive_folder_id.as_deref(),
                        cfg.drive_db_file_id.as_deref(),
                        DRIVE_DB_SNAPSHOT_FILE_NAME,
                        "application/gzip",
                        &artifact.gzip_path,
                    )
                    .await?
            }
            Err(err) => return Err(err),
        };

        let synced_at = format_utc_now();
        cfg.drive_folder_id = Some(handle.folder_id);
        cfg.drive_db_file_id = Some(handle.file_id.clone());
        cfg.last_db_synced_at = Some(synced_at.clone());
        cfg.last_db_snapshot_bytes = Some(artifact.compressed_bytes);

        self.config_store
            .set_google_drive_config(&cfg)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(DatabaseSnapshotSummary {
            raw_db_bytes: artifact.raw_db_bytes,
            compressed_bytes: artifact.compressed_bytes,
            file_id: handle.file_id,
            synced_at,
        })
    }

    /// Invoked after `DailySyncService` finishes when `daily_db_snapshot_enabled` is true.
    pub async fn trigger_daily_db_snapshot_if_enabled(&self) {
        let cfg = self
            .config_store
            .get_google_drive_config()
            .await
            .unwrap_or_default();
        let reconnect = self.runtime.read().await.reconnect_required;
        if !cfg.is_connected() || !cfg.daily_db_snapshot_enabled || reconnect {
            return;
        }
        let now_secs = epoch_now_secs();
        if let Some(last_secs) = cfg
            .last_db_synced_at
            .as_deref()
            .and_then(engine::pure::daily_export::parse_rfc3339_to_timestamp)
        {
            if now_secs.saturating_sub(last_secs) < 86_400 {
                tracing::info!(
                    "Daily sync: Tier 2 Google Drive DB snapshot skipped (last backup within 24-hour cooldown window)"
                );
                return;
            }
        }
        tracing::info!("Daily sync: starting scheduled Tier 2 Google Drive DB snapshot");
        let _ = self.backup_full_database_now().await;
    }

    /// Downloads Tier 2 `tellywatch.db.gz`, pauses background workers cleanly, verifies & atomically
    /// hot-swaps the SQLite pool, overlays Tier 1 `tellywatch-backup.json`, and resumes workers.
    pub async fn restore_full_database_now(&self) -> Result<DatabaseRestoreSummary, EngineError> {
        self.run_backup_op(
            CloudBackupSyncState::RestoringDatabase,
            "Google Drive Tier 2 full DB restore",
            DRIVE_DB_SNAPSHOT_FILE_NAME,
            self.restore_full_database_inner(),
            |s| {
                format!(
                    "{} restored (Tier 1 overlay applied={})",
                    format_bytes(s.restored_db_bytes),
                    s.overlay_applied,
                )
            },
        )
        .await
    }

    async fn restore_full_database_inner(&self) -> Result<DatabaseRestoreSummary, EngineError> {
        let mut cfg = self.require_connected_config().await?;
        let dl_dir =
            std::env::temp_dir().join(format!("tellywatch-restore-dl-{}", generate_random_token()));
        tokio::fs::create_dir_all(&dl_dir).await.map_err(|e| {
            EngineError::DatabaseError(format!("Failed creating temp restore dir: {e}"))
        })?;
        let _dl_dir_guard = TempRestoreDirGuard(dl_dir.clone());
        let dl_path = dl_dir.join(DRIVE_DB_SNAPSHOT_FILE_NAME);

        let token = self.ensure_access_token(&mut cfg, false).await?;
        let dl_res = match self
            .drive_provider
            .download_binary_file_to_path(
                &token,
                cfg.drive_folder_id.as_deref(),
                cfg.drive_db_file_id.as_deref(),
                DRIVE_DB_SNAPSHOT_FILE_NAME,
                &dl_path,
            )
            .await
        {
            Ok(v) => v,
            Err(err) if is_retryable_401(&err) => {
                let fresh = self.ensure_access_token(&mut cfg, true).await?;
                self.drive_provider
                    .download_binary_file_to_path(
                        &fresh,
                        cfg.drive_folder_id.as_deref(),
                        cfg.drive_db_file_id.as_deref(),
                        DRIVE_DB_SNAPSHOT_FILE_NAME,
                        &dl_path,
                    )
                    .await?
            }
            Err(err) => return Err(err),
        };

        let Some((db_handle, compressed_bytes)) = dl_res else {
            return Err(EngineError::NotFound(format!(
                "No full database backup ({DRIVE_DB_SNAPSHOT_FILE_NAME}) found on Google Drive"
            )));
        };
        tracing::info!(
            "Google Drive Tier 2 snapshot downloaded ({}); pausing workers for atomic DB swap...",
            format_bytes(compressed_bytes),
        );

        let _worker_pause = match self.worker_coordinator {
            Some(ref wc) => Some(wc.pause_for_db_swap().await),
            None => None,
        };

        let restored_db_bytes = self
            .backup_store
            .replace_database_from_gzip(&dl_path)
            .await?;

        // Automatically overlay Tier 1 JSON on top so post-snapshot clicks are preserved.
        let mut overlay_applied = false;
        let mut user_overlay_summary = None;
        if let Some((user_handle, raw_json)) = self.download_json_with_retry(&mut cfg).await? {
            let payload: UserBackupPayload = serde_json::from_str(&raw_json).map_err(|e| {
                EngineError::DatabaseError(format!(
                    "Malformed Tier 1 overlay backup JSON during DB restore: {e}"
                ))
            })?;
            let summary = self.backup_store.import_user_backup(&payload).await?;
            overlay_applied = true;
            user_overlay_summary = Some(summary);
            if !user_handle.folder_id.is_empty() {
                cfg.drive_folder_id = Some(user_handle.folder_id);
            }
            cfg.drive_user_file_id = Some(user_handle.file_id);
            cfg.last_user_show_count = Some(payload.watchlist.len() as u64);
            cfg.last_user_episode_count = Some(payload.watched_episodes.len() as u64);
            cfg.last_user_payload_bytes = Some(raw_json.len() as u64);
        }

        drop(_worker_pause);
        self.invalidate_stats_cache().await;

        if !db_handle.folder_id.is_empty() {
            cfg.drive_folder_id = Some(db_handle.folder_id);
        }
        cfg.drive_db_file_id = Some(db_handle.file_id);
        cfg.last_db_synced_at = Some(format_utc_now());
        cfg.last_db_snapshot_bytes = Some(compressed_bytes);
        let _ = self.config_store.set_google_drive_config(&cfg).await;

        Ok(DatabaseRestoreSummary {
            compressed_bytes,
            restored_db_bytes,
            overlay_applied,
            user_overlay_summary,
        })
    }
}
