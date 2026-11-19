use async_trait::async_trait;
use shared::models::{BackupRestoreSummary, EngineError, UserBackupPayload};
use std::path::{Path, PathBuf};

/// Temporary artifact produced by `VACUUM INTO` + Gzip compression, cleaned up automatically on drop.
#[derive(Debug)]
pub struct SnapshotExportArtifact {
    temp_dir: PathBuf,
    pub gzip_path: PathBuf,
    pub raw_db_bytes: u64,
    pub compressed_bytes: u64,
}

impl SnapshotExportArtifact {
    /// Creates a new `SnapshotExportArtifact` owning `temp_dir` for automatic RAII cleanup.
    pub fn new(
        temp_dir: PathBuf,
        gzip_path: PathBuf,
        raw_db_bytes: u64,
        compressed_bytes: u64,
    ) -> Self {
        Self {
            temp_dir,
            gzip_path,
            raw_db_bytes,
            compressed_bytes,
        }
    }

    /// Returns the temporary working directory path owning the compressed artifact.
    pub fn temp_dir(&self) -> &Path {
        &self.temp_dir
    }
}

impl Drop for SnapshotExportArtifact {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.temp_dir);
    }
}

/// OAuth 2.0 token response returned by Google Identity token endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoogleOAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in_secs: u64,
    pub token_type: String,
    pub scope: Option<String>,
}

/// Remote file descriptor returned by Google Drive REST v3 operations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriveFileHandle {
    pub folder_id: String,
    pub file_id: String,
    pub file_name: String,
    pub size_bytes: Option<u64>,
    pub modified_time: Option<String>,
}

/// OAuth 2.0 scope granting per-file Google Drive access for TellyWatch-created files and folders.
pub const GOOGLE_DRIVE_FILE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

/// Returns true if an OAuth 2.0 `scope` string includes Google Drive file access.
pub fn has_required_drive_scope(scope: Option<&str>) -> bool {
    scope.is_some_and(|raw| {
        raw.split_whitespace().any(|token| {
            token == GOOGLE_DRIVE_FILE_SCOPE || token == "https://www.googleapis.com/auth/drive"
        })
    })
}

/// Returns true if an `EngineError` indicates revoked or invalid Google OAuth credentials
/// requiring explicit user reconnection.
pub fn is_permanent_auth_error(err: &EngineError) -> bool {
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("invalid_grant")
        || lower.contains("invalid_client")
        || lower.contains("oauth_unauthorized")
        || lower.contains("http 401")
        || lower.contains("http 403")
        || lower.contains("unauthorized_client")
        || lower.contains("access_token_scope_insufficient")
        || lower.contains("insufficientpermissions")
}

/// Generates a random v4 UUID token string for CSRF state or temporary staging paths.
pub fn generate_random_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Persistence interface for dual-tier user backup export/restore and full SQLite snapshot swap.
#[async_trait]
pub trait UserBackupStore: Send + Sync {
    /// Exports Tier 1 user state (`user_subscriptions`, `watchlist` + minimal stubs, `user_watch_history`).
    async fn export_user_backup(&self) -> Result<UserBackupPayload, EngineError>;

    /// Atomically imports Tier 1 user state inside a single transaction with FK-safe stubs and Priority-100 queue items.
    async fn import_user_backup(
        &self,
        payload: &UserBackupPayload,
    ) -> Result<BackupRestoreSummary, EngineError>;

    /// Executes online `VACUUM INTO` into a temp file and streams Gzip compression to a temp `.db.gz` file.
    async fn export_full_database_snapshot(&self) -> Result<SnapshotExportArtifact, EngineError>;

    /// Decompresses `gzip_path`, verifies `PRAGMA quick_check == "ok"`, atomically swaps the live SQLite DB,
    /// cleans stale `-wal`/`-shm` files, reopens the connection pool, and runs pending migrations.
    async fn replace_database_from_gzip(&self, gzip_path: &Path) -> Result<u64, EngineError>;
}

/// Cloud storage provider interface for Google Drive OAuth 2.0 and dual-tier file operations.
#[async_trait]
pub trait CloudDriveProvider: Send + Sync {
    /// Builds an OAuth 2.0 authorization URL with offline access and consent prompt.
    fn build_authorization_url(&self, client_id: &str, redirect_uri: &str, state: &str) -> String;

    /// Exchanges an authorization code for access and refresh tokens.
    async fn exchange_authorization_code(
        &self,
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
    ) -> Result<GoogleOAuthTokens, EngineError>;

    /// Exchanges a persistent refresh token for a fresh short-lived access token.
    async fn refresh_access_token(
        &self,
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
    ) -> Result<GoogleOAuthTokens, EngineError>;

    /// Retrieves the authenticated Google account email address, if available.
    async fn fetch_account_email(&self, access_token: &str) -> Result<Option<String>, EngineError>;

    /// Uploads or updates a JSON file (Tier 1 backup) inside the visible `TellyWatch` Drive folder.
    async fn upload_json_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        payload_json: &str,
    ) -> Result<DriveFileHandle, EngineError>;

    /// Downloads a JSON file from Drive by cached file ID or folder+name lookup.
    async fn download_json_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
    ) -> Result<Option<(DriveFileHandle, String)>, EngineError>;

    /// Uploads or updates a binary file (Tier 2 gzipped DB) using Drive v3 resumable chunked upload.
    async fn upload_resumable_binary_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        mime_type: &str,
        source_path: &Path,
    ) -> Result<DriveFileHandle, EngineError>;

    /// Streams a remote binary file directly to `dest_path` on disk, returning its handle and byte size.
    async fn download_binary_file_to_path(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        dest_path: &Path,
    ) -> Result<Option<(DriveFileHandle, u64)>, EngineError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_required_drive_scope_validates_drive_permissions() {
        assert!(has_required_drive_scope(Some(GOOGLE_DRIVE_FILE_SCOPE)));
        assert!(has_required_drive_scope(Some(
            "https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/drive.file"
        )));
        assert!(has_required_drive_scope(Some(
            "https://www.googleapis.com/auth/drive"
        )));
        assert!(!has_required_drive_scope(Some(
            "https://www.googleapis.com/auth/userinfo.email"
        )));
        assert!(!has_required_drive_scope(Some("")));
        assert!(!has_required_drive_scope(None));
    }

    #[test]
    fn is_permanent_auth_error_detects_insufficient_scope_errors() {
        let scope_err = EngineError::ConnectionFailed(
            "Drive failure: ACCESS_TOKEN_SCOPE_INSUFFICIENT".to_string(),
        );
        assert!(is_permanent_auth_error(&scope_err));

        let perm_err = EngineError::ConnectionFailed("reason: insufficientPermissions".to_string());
        assert!(is_permanent_auth_error(&perm_err));
    }
}
