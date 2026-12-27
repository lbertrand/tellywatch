use serde::{Deserialize, Serialize};

/// Current schema version for Tier 1 user-state JSON backups.
pub const USER_BACKUP_SCHEMA_VERSION: u32 = 1;

/// Visible root folder name created inside the user's Google Drive.
pub const DRIVE_BACKUP_FOLDER_NAME: &str = "TellyWatch";

/// Tier 1 lightweight JSON backup filename stored in Google Drive.
pub const DRIVE_USER_BACKUP_FILE_NAME: &str = "tellywatch-backup.json";

/// Tier 2 gzipped full SQLite database snapshot filename stored in Google Drive.
pub const DRIVE_DB_SNAPSHOT_FILE_NAME: &str = "tellywatch.db.gz";

fn default_true() -> bool {
    true
}

/// Minimal watchlist show metadata stub included in Tier 1 backups for FK-safe blank-DB restores.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupWatchlistShow {
    pub show_id: String,
    pub title: String,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub release_year: Option<u32>,
    #[serde(default)]
    pub origin_country: Option<String>,
    #[serde(default)]
    pub original_network: Option<String>,
    #[serde(default)]
    pub added_at: Option<String>,
}

/// Single watched episode entry included in Tier 1 backups (`season_number > 0`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupWatchedEpisode {
    pub show_id: String,
    pub season_number: u32,
    pub episode_number: u32,
    #[serde(default)]
    pub watched_at: Option<String>,
}

/// Provider subscription toggle state included in Tier 1 backups.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupSubscriptionEntry {
    pub provider_id: String,
    pub is_enabled: bool,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub provider_type: Option<String>,
    #[serde(default)]
    pub icon_slug: Option<String>,
}

/// Single ignored show entry included in Tier 1 backups.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupIgnoredShow {
    #[serde(default)]
    pub show_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub normalized_title: Option<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

/// Tier 1 portable user-state JSON payload (`TellyWatch/tellywatch-backup.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserBackupPayload {
    pub schema_version: u32,
    pub exported_at: String,
    pub app_version: String,
    #[serde(default)]
    pub subscriptions: Vec<BackupSubscriptionEntry>,
    #[serde(default)]
    pub watchlist: Vec<BackupWatchlistShow>,
    #[serde(default)]
    pub watched_episodes: Vec<BackupWatchedEpisode>,
    #[serde(default)]
    pub ignored_shows: Vec<BackupIgnoredShow>,
}

impl Default for UserBackupPayload {
    fn default() -> Self {
        Self {
            schema_version: USER_BACKUP_SCHEMA_VERSION,
            exported_at: String::new(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            subscriptions: Vec::new(),
            watchlist: Vec::new(),
            watched_episodes: Vec::new(),
            ignored_shows: Vec::new(),
        }
    }
}

/// Summary returned after restoring Tier 1 user data into SQLite.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupRestoreSummary {
    pub restored_watchlist_shows: u64,
    pub restored_watched_episodes: u64,
    pub restored_subscriptions: u64,
    pub queued_hydration_shows: u64,
    #[serde(default)]
    pub restored_ignored_shows: u64,
}

/// Summary returned after creating and uploading a Tier 2 gzipped full SQLite snapshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DatabaseSnapshotSummary {
    pub raw_db_bytes: u64,
    pub compressed_bytes: u64,
    pub file_id: String,
    pub synced_at: String,
}

/// Alias preserving external spec DTO naming.
pub type DatabaseSnapshotResult = DatabaseSnapshotSummary;

/// Summary returned after restoring a Tier 2 full SQLite snapshot and applying Tier 1 overlay.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DatabaseRestoreSummary {
    pub compressed_bytes: u64,
    pub restored_db_bytes: u64,
    pub overlay_applied: bool,
    #[serde(default)]
    pub user_overlay_summary: Option<BackupRestoreSummary>,
}

/// Live operational state of the Google Drive cloud backup coordinator.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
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

/// Local TOML configuration section `[google_drive]` persisted in `~/.tellywatch/tellywatch.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleDriveConfig {
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub account_email: Option<String>,
    #[serde(default)]
    pub drive_folder_id: Option<String>,
    #[serde(default)]
    pub drive_user_file_id: Option<String>,
    #[serde(default)]
    pub drive_db_file_id: Option<String>,
    #[serde(default)]
    pub last_user_synced_at: Option<String>,
    #[serde(default)]
    pub last_user_show_count: Option<u64>,
    #[serde(default)]
    pub last_user_episode_count: Option<u64>,
    #[serde(default)]
    pub last_user_payload_bytes: Option<u64>,
    #[serde(default)]
    pub last_db_synced_at: Option<String>,
    #[serde(default)]
    pub last_db_snapshot_bytes: Option<u64>,
    #[serde(default = "default_true")]
    pub auto_sync_enabled: bool,
    #[serde(default = "default_true")]
    pub daily_db_snapshot_enabled: bool,
}

impl Default for GoogleDriveConfig {
    fn default() -> Self {
        Self {
            client_id: None,
            client_secret: None,
            refresh_token: None,
            account_email: None,
            drive_folder_id: None,
            drive_user_file_id: None,
            drive_db_file_id: None,
            last_user_synced_at: None,
            last_user_show_count: None,
            last_user_episode_count: None,
            last_user_payload_bytes: None,
            last_db_synced_at: None,
            last_db_snapshot_bytes: None,
            auto_sync_enabled: true,
            daily_db_snapshot_enabled: true,
        }
    }
}

impl GoogleDriveConfig {
    /// Returns true if both OAuth Client ID and Client Secret are configured and non-empty.
    pub fn has_oauth_client(&self) -> bool {
        self.client_id
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            && self
                .client_secret
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }

    /// Returns true if OAuth client credentials and a persistent refresh token are present.
    pub fn is_connected(&self) -> bool {
        self.has_oauth_client()
            && self
                .refresh_token
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }

    /// Produces a secret-redacted configuration summary safe to expose to the UI/REST API.
    pub fn to_summary(&self) -> GoogleDriveConfigSummary {
        GoogleDriveConfigSummary {
            client_id: self
                .client_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            has_client_secret: self
                .client_secret
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            is_connected: self.is_connected(),
            account_email: self.account_email.clone(),
            folder_name: DRIVE_BACKUP_FOLDER_NAME.to_string(),
            auto_sync_enabled: self.auto_sync_enabled,
            daily_db_snapshot_enabled: self.daily_db_snapshot_enabled,
        }
    }
}

/// Redacted Google Drive configuration view returned over REST (never contains secrets).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleDriveConfigSummary {
    #[serde(default)]
    pub client_id: Option<String>,
    pub has_client_secret: bool,
    pub is_connected: bool,
    #[serde(default)]
    pub account_email: Option<String>,
    pub folder_name: String,
    pub auto_sync_enabled: bool,
    pub daily_db_snapshot_enabled: bool,
}

impl Default for GoogleDriveConfigSummary {
    fn default() -> Self {
        Self {
            client_id: None,
            has_client_secret: false,
            is_connected: false,
            account_email: None,
            folder_name: DRIVE_BACKUP_FOLDER_NAME.to_string(),
            auto_sync_enabled: true,
            daily_db_snapshot_enabled: true,
        }
    }
}

/// Request payload for `POST /api/v1/backup/config`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleDriveConfigUpdateRequest {
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default)]
    pub auto_sync_enabled: Option<bool>,
    #[serde(default)]
    pub daily_db_snapshot_enabled: Option<bool>,
}

/// Combined status payload returned by `GET /api/v1/backup/status`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudBackupStatusResponse {
    pub state: CloudBackupSyncState,
    pub config: GoogleDriveConfigSummary,
    #[serde(default)]
    pub last_user_synced_at: Option<String>,
    #[serde(default)]
    pub last_user_show_count: Option<u64>,
    #[serde(default)]
    pub last_user_episode_count: Option<u64>,
    #[serde(default)]
    pub last_user_payload_bytes: Option<u64>,
    #[serde(default)]
    pub last_db_synced_at: Option<String>,
    #[serde(default)]
    pub last_db_snapshot_bytes: Option<u64>,
    #[serde(default)]
    pub last_error: Option<String>,
    pub reconnect_required: bool,
}

/// Response returned by `GET /api/v1/backup/google/auth-url`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleAuthUrlResponse {
    pub auth_url: String,
    pub state: String,
}

/// Response returned by `POST /api/v1/backup/sync`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserSyncResultResponse {
    pub file_id: String,
    pub synced_at: String,
    pub watchlist_shows: u64,
    pub watched_episodes: u64,
    pub payload_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_backup_payload_defaults_to_schema_v1() {
        let payload = UserBackupPayload::default();
        assert_eq!(payload.schema_version, USER_BACKUP_SCHEMA_VERSION);
        assert_eq!(payload.schema_version, 1);
    }

    #[test]
    fn status_response_never_serializes_oauth_secrets_or_refresh_tokens() {
        let cfg = GoogleDriveConfig {
            client_id: Some("client-123".to_string()),
            client_secret: Some("super_secret_value".to_string()),
            refresh_token: Some("refresh_token_secret_value".to_string()),
            account_email: Some("user@example.com".to_string()),
            drive_folder_id: Some("folder-1".to_string()),
            drive_user_file_id: Some("file-json-1".to_string()),
            drive_db_file_id: Some("file-db-1".to_string()),
            last_user_synced_at: Some("2026-11-18T21:20:00Z".to_string()),
            last_user_show_count: Some(12),
            last_user_episode_count: Some(144),
            last_user_payload_bytes: Some(4096),
            last_db_synced_at: Some("2026-11-18T04:15:00Z".to_string()),
            last_db_snapshot_bytes: Some(419_430_400),
            auto_sync_enabled: true,
            daily_db_snapshot_enabled: true,
        };

        assert!(cfg.has_oauth_client());
        assert!(cfg.is_connected());

        let summary = cfg.to_summary();
        let status = CloudBackupStatusResponse {
            state: CloudBackupSyncState::Idle,
            config: summary,
            last_user_synced_at: cfg.last_user_synced_at.clone(),
            last_user_show_count: cfg.last_user_show_count,
            last_user_episode_count: cfg.last_user_episode_count,
            last_user_payload_bytes: cfg.last_user_payload_bytes,
            last_db_synced_at: cfg.last_db_synced_at.clone(),
            last_db_snapshot_bytes: cfg.last_db_snapshot_bytes,
            last_error: None,
            reconnect_required: false,
        };

        let json = serde_json::to_string(&status).expect("serialize status");
        assert!(!json.contains("super_secret_value"));
        assert!(!json.contains("refresh_token_secret_value"));
        assert!(!json.contains("\"client_secret\""));
        assert!(!json.contains("refresh_token"));
        assert!(json.contains("\"has_client_secret\":true"));
        assert!(json.contains("user@example.com"));
        assert!(json.contains("TellyWatch"));
    }

    #[test]
    fn optional_backup_fields_deserialize_from_legacy_or_minimal_json() {
        let raw = r#"{
            "schema_version": 1,
            "exported_at": "2026-11-18T12:00:00Z",
            "app_version": "0.1.0",
            "subscriptions": [{"provider_id": "bbc_iplayer", "is_enabled": true}],
            "watchlist": [{"show_id": "999", "title": "Test Show"}],
            "watched_episodes": [{"show_id": "999", "season_number": 1, "episode_number": 2}]
        }"#;
        let parsed: UserBackupPayload = serde_json::from_str(raw).expect("parse minimal backup");
        assert_eq!(parsed.watchlist.len(), 1);
        assert_eq!(parsed.watchlist[0].poster_url, None);
        assert_eq!(parsed.subscriptions[0].name, None);
        assert_eq!(parsed.watched_episodes[0].watched_at, None);
    }
}
