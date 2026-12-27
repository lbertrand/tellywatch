use async_trait::async_trait;
use shared::models::{
    BackupRestoreSummary, EngineError, UserBackupPayload, DRIVE_BACKUP_FOLDER_NAME,
    USER_BACKUP_SCHEMA_VERSION,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::traits::{
    generate_random_token, CloudDriveProvider, DriveFileHandle, GoogleOAuthTokens,
    SnapshotExportArtifact, UserBackupStore,
};

/// In-memory mock implementation of `UserBackupStore` for unit and integration testing.
#[derive(Debug, Clone, Default)]
pub struct MockUserBackupStore {
    pub payload: Arc<RwLock<UserBackupPayload>>,
    pub last_restored_payload: Arc<RwLock<Option<UserBackupPayload>>>,
    pub snapshot_bytes: Arc<RwLock<Vec<u8>>>,
    pub last_replaced_gzip_bytes: Arc<RwLock<Option<Vec<u8>>>>,
    pub export_count: Arc<AtomicUsize>,
    pub import_count: Arc<AtomicUsize>,
    pub snapshot_count: Arc<AtomicUsize>,
    pub replace_count: Arc<AtomicUsize>,
    pub fail_next_replace: Arc<AtomicBool>,
}

impl MockUserBackupStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl UserBackupStore for MockUserBackupStore {
    async fn export_user_backup(&self) -> Result<UserBackupPayload, EngineError> {
        self.export_count.fetch_add(1, Ordering::SeqCst);
        Ok(self.payload.read().await.clone())
    }

    async fn import_user_backup(
        &self,
        payload: &UserBackupPayload,
    ) -> Result<BackupRestoreSummary, EngineError> {
        if payload.schema_version != USER_BACKUP_SCHEMA_VERSION {
            return Err(EngineError::DatabaseError(format!(
                "Unsupported schema version {}",
                payload.schema_version
            )));
        }
        self.import_count.fetch_add(1, Ordering::SeqCst);
        *self.last_restored_payload.write().await = Some(payload.clone());
        *self.payload.write().await = payload.clone();
        Ok(BackupRestoreSummary {
            restored_watchlist_shows: payload.watchlist.len() as u64,
            restored_watched_episodes: payload.watched_episodes.len() as u64,
            restored_subscriptions: payload.subscriptions.len() as u64,
            queued_hydration_shows: payload.watchlist.len() as u64,
            restored_ignored_shows: payload.ignored_shows.len() as u64,
        })
    }

    async fn export_full_database_snapshot(&self) -> Result<SnapshotExportArtifact, EngineError> {
        self.snapshot_count.fetch_add(1, Ordering::SeqCst);
        let bytes = self.snapshot_bytes.read().await.clone();
        let raw_len = bytes.len() as u64;

        let dir =
            std::env::temp_dir().join(format!("tellywatch-mock-snap-{}", generate_random_token()));
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let gzip_path = dir.join("tellywatch.db.gz");

        tokio::fs::write(&gzip_path, &bytes)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(SnapshotExportArtifact::new(
            dir,
            gzip_path,
            raw_len,
            bytes.len() as u64,
        ))
    }

    async fn replace_database_from_gzip(&self, gzip_path: &Path) -> Result<u64, EngineError> {
        if self.fail_next_replace.swap(false, Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock PRAGMA quick_check failure".to_string(),
            ));
        }
        let bytes = tokio::fs::read(gzip_path)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let len = bytes.len() as u64;
        *self.last_replaced_gzip_bytes.write().await = Some(bytes);
        self.replace_count.fetch_add(1, Ordering::SeqCst);
        Ok(len)
    }
}

type MockJsonFileMap = Arc<RwLock<HashMap<String, (DriveFileHandle, String)>>>;
type MockBinaryFileMap = Arc<RwLock<HashMap<String, (DriveFileHandle, Vec<u8>)>>>;

/// In-memory mock implementation of `CloudDriveProvider` simulating Google OAuth 2.0 and Drive v3.
#[derive(Debug, Clone, Default)]
pub struct MockCloudDriveProvider {
    pub json_files: MockJsonFileMap,
    pub binary_files: MockBinaryFileMap,
    pub folder_id: String,
    pub account_email: String,
    pub fail_uploads: Arc<AtomicBool>,
    pub fail_refresh_invalid_grant: Arc<AtomicBool>,
    pub user_upload_count: Arc<AtomicUsize>,
    pub db_upload_count: Arc<AtomicUsize>,
}

impl MockCloudDriveProvider {
    pub fn new() -> Self {
        Self {
            json_files: Arc::new(RwLock::new(HashMap::new())),
            binary_files: Arc::new(RwLock::new(HashMap::new())),
            folder_id: "mock-folder-tellywatch".to_string(),
            account_email: "mock-user@example.com".to_string(),
            fail_uploads: Arc::new(AtomicBool::new(false)),
            fail_refresh_invalid_grant: Arc::new(AtomicBool::new(false)),
            user_upload_count: Arc::new(AtomicUsize::new(0)),
            db_upload_count: Arc::new(AtomicUsize::new(0)),
        }
    }
}

#[async_trait]
impl CloudDriveProvider for MockCloudDriveProvider {
    fn build_authorization_url(&self, client_id: &str, redirect_uri: &str, state: &str) -> String {
        format!(
            "https://accounts.google.com/o/oauth2/v2/auth?client_id={client_id}&redirect_uri={redirect_uri}&response_type=code&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.file%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fuserinfo.email&access_type=offline&prompt=consent&state={state}"
        )
    }

    async fn exchange_authorization_code(
        &self,
        _client_id: &str,
        _client_secret: &str,
        code: &str,
        _redirect_uri: &str,
    ) -> Result<GoogleOAuthTokens, EngineError> {
        if code == "bad_code" {
            return Err(EngineError::ConnectionFailed(
                "HTTP 400 invalid_grant: bad authorization code".to_string(),
            ));
        }
        if code == "missing_drive_scope" {
            return Ok(GoogleOAuthTokens {
                access_token: "mock-email-only-token".to_string(),
                refresh_token: Some("mock-email-only-refresh".to_string()),
                expires_in_secs: 3600,
                token_type: "Bearer".to_string(),
                scope: Some("https://www.googleapis.com/auth/userinfo.email".to_string()),
            });
        }
        Ok(GoogleOAuthTokens {
            access_token: "mock-access-token".to_string(),
            refresh_token: Some("mock-refresh-token".to_string()),
            expires_in_secs: 3600,
            token_type: "Bearer".to_string(),
            scope: Some("https://www.googleapis.com/auth/drive.file".to_string()),
        })
    }

    async fn refresh_access_token(
        &self,
        _client_id: &str,
        _client_secret: &str,
        refresh_token: &str,
    ) -> Result<GoogleOAuthTokens, EngineError> {
        if self.fail_refresh_invalid_grant.load(Ordering::SeqCst)
            || refresh_token == "revoked_token"
        {
            return Err(EngineError::ConnectionFailed(
                "HTTP 400 invalid_grant: Token has been expired or revoked".to_string(),
            ));
        }
        Ok(GoogleOAuthTokens {
            access_token: "mock-refreshed-access-token".to_string(),
            refresh_token: None,
            expires_in_secs: 3600,
            token_type: "Bearer".to_string(),
            scope: None,
        })
    }

    async fn fetch_account_email(
        &self,
        _access_token: &str,
    ) -> Result<Option<String>, EngineError> {
        Ok(Some(self.account_email.clone()))
    }

    async fn upload_json_file(
        &self,
        _access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        payload_json: &str,
    ) -> Result<DriveFileHandle, EngineError> {
        if self.fail_uploads.load(Ordering::SeqCst) {
            return Err(EngineError::ConnectionFailed(
                "Mock Drive unreachable (HTTP 503)".to_string(),
            ));
        }
        self.user_upload_count.fetch_add(1, Ordering::SeqCst);
        let fid = folder_id
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.folder_id)
            .to_string();
        let id = file_id
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("mock-file-{file_name}"));
        let handle = DriveFileHandle {
            folder_id: fid,
            file_id: id,
            file_name: file_name.to_string(),
            size_bytes: Some(payload_json.len() as u64),
            modified_time: Some("2026-11-19T12:00:00Z".to_string()),
        };
        self.json_files.write().await.insert(
            file_name.to_string(),
            (handle.clone(), payload_json.to_string()),
        );
        Ok(handle)
    }

    async fn download_json_file(
        &self,
        _access_token: &str,
        _folder_id: Option<&str>,
        _file_id: Option<&str>,
        file_name: &str,
    ) -> Result<Option<(DriveFileHandle, String)>, EngineError> {
        let guard = self.json_files.read().await;
        Ok(guard.get(file_name).cloned())
    }

    async fn upload_resumable_binary_file(
        &self,
        _access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        _mime_type: &str,
        source_path: &Path,
    ) -> Result<DriveFileHandle, EngineError> {
        if self.fail_uploads.load(Ordering::SeqCst) {
            return Err(EngineError::ConnectionFailed(
                "Mock Drive resumable upload failed (HTTP 503)".to_string(),
            ));
        }
        let bytes = tokio::fs::read(source_path)
            .await
            .map_err(|e| EngineError::ConnectionFailed(e.to_string()))?;
        self.db_upload_count.fetch_add(1, Ordering::SeqCst);
        let fid = folder_id
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.folder_id)
            .to_string();
        let id = file_id
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("mock-db-file-{DRIVE_BACKUP_FOLDER_NAME}"));
        let handle = DriveFileHandle {
            folder_id: fid,
            file_id: id,
            file_name: file_name.to_string(),
            size_bytes: Some(bytes.len() as u64),
            modified_time: Some("2026-11-19T12:00:00Z".to_string()),
        };
        self.binary_files
            .write()
            .await
            .insert(file_name.to_string(), (handle.clone(), bytes));
        Ok(handle)
    }

    async fn download_binary_file_to_path(
        &self,
        _access_token: &str,
        _folder_id: Option<&str>,
        _file_id: Option<&str>,
        file_name: &str,
        dest_path: &Path,
    ) -> Result<Option<(DriveFileHandle, u64)>, EngineError> {
        let guard = self.binary_files.read().await;
        let Some((handle, bytes)) = guard.get(file_name) else {
            return Ok(None);
        };
        tokio::fs::write(dest_path, bytes)
            .await
            .map_err(|e| EngineError::ConnectionFailed(e.to_string()))?;
        Ok(Some((handle.clone(), bytes.len() as u64)))
    }
}
