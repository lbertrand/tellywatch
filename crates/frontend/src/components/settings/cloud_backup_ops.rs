use leptos::prelude::*;
use shared::models::{
    BackupRestoreSummary, CloudBackupStatusResponse, CloudBackupSyncState, DatabaseRestoreSummary,
    DatabaseSnapshotSummary, GoogleDriveConfigUpdateRequest, UserSyncResultResponse,
};

#[cfg(target_arch = "wasm32")]
use gloo_net::http::Request;
#[cfg(target_arch = "wasm32")]
use shared::models::GoogleAuthUrlResponse;

use super::catalog_status_format::format_last_synced;

/// Distinguishes confirmation prompts before executing destructive restore operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreConfirmKind {
    UserData,
    FullDatabase,
}

fn format_thousands(n: u64) -> String {
    let s = n.to_string();
    if s.len() <= 3 {
        return s;
    }
    let mut result = String::with_capacity(s.len() + s.len() / 3);
    let len = s.len();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}

/// Formats byte counts cleanly as B, KB, MB, or GB.
pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * 1024 * 1024;

    if bytes < KB {
        format!("{bytes} B")
    } else if bytes < MB {
        let kb = ((bytes as f64) / (KB as f64)).round().max(1.0) as u64;
        format!("{kb} KB")
    } else if bytes < GB {
        let mb = (bytes as f64) / (MB as f64);
        if mb >= 100.0 {
            format!("{:.0} MB", mb)
        } else {
            format!("{mb:.1} MB")
        }
    } else {
        let gb = (bytes as f64) / (GB as f64);
        format!("{gb:.2} GB")
    }
}

/// Returns true while any active Tier 1 or Tier 2 backup/restore operation is in flight.
pub fn is_backup_operation_active(state: CloudBackupSyncState) -> bool {
    matches!(
        state,
        CloudBackupSyncState::SyncingUserData
            | CloudBackupSyncState::BackingUpDatabase
            | CloudBackupSyncState::RestoringUserData
            | CloudBackupSyncState::RestoringDatabase
    )
}

/// Maps `CloudBackupSyncState` into badge CSS class and user-visible status label.
pub fn format_backup_state_badge(
    state: CloudBackupSyncState,
    account_email: Option<&str>,
    reconnect_required: bool,
) -> (&'static str, String) {
    match state {
        CloudBackupSyncState::Disconnected => ("status-idle", "Disconnected".to_string()),
        CloudBackupSyncState::Idle => (
            "status-success",
            match account_email {
                Some(email) => format!("Connected as {email}"),
                None => "Connected".to_string(),
            },
        ),
        CloudBackupSyncState::PendingDebounce => {
            ("status-partial", "Sync Scheduled (3s)...".to_string())
        }
        CloudBackupSyncState::SyncingUserData => {
            ("status-partial", "Syncing User Data...".to_string())
        }
        CloudBackupSyncState::BackingUpDatabase => {
            ("status-partial", "Backing Up Full DB...".to_string())
        }
        CloudBackupSyncState::RestoringUserData => {
            ("status-partial", "Restoring User Data...".to_string())
        }
        CloudBackupSyncState::RestoringDatabase => {
            ("status-partial", "Restoring Full DB...".to_string())
        }
        CloudBackupSyncState::Error => (
            "status-failed",
            if reconnect_required {
                "Reconnect Required".to_string()
            } else {
                "Sync Error".to_string()
            },
        ),
    }
}

/// Formats the Tier 1 user data sync line with timestamp, show/episode counts, and payload size.
pub fn format_user_sync_meta(status: &CloudBackupStatusResponse) -> String {
    let Some(ref synced_at) = status.last_user_synced_at else {
        return "Last synced: Never synced".to_string();
    };
    let ts = format_last_synced(Some(synced_at));
    match (
        status.last_user_show_count,
        status.last_user_episode_count,
        status.last_user_payload_bytes,
    ) {
        (Some(shows), Some(eps), Some(bytes)) => format!(
            "Last synced: {ts} • {} shows, {} episodes (~{})",
            format_thousands(shows),
            format_thousands(eps),
            format_bytes(bytes)
        ),
        _ => format!("Last synced: {ts}"),
    }
}

/// Formats the Tier 2 full DB snapshot line with timestamp and compressed size.
pub fn format_db_sync_meta(status: &CloudBackupStatusResponse) -> String {
    let Some(ref synced_at) = status.last_db_synced_at else {
        return "Last snapshot: Never backed up".to_string();
    };
    let ts = format_last_synced(Some(synced_at));
    match status.last_db_snapshot_bytes {
        Some(bytes) => format!("Last snapshot: {ts} • {} compressed", format_bytes(bytes)),
        None => format!("Last snapshot: {ts}"),
    }
}

/// Formats restore summary message after Tier 1 User Data restore.
pub fn format_user_restore_summary(summary: &BackupRestoreSummary) -> String {
    format!(
        "Restored {} watchlist shows, {} watched episodes, and {} subscriptions ({} queued for hydration).",
        format_thousands(summary.restored_watchlist_shows),
        format_thousands(summary.restored_watched_episodes),
        format_thousands(summary.restored_subscriptions),
        format_thousands(summary.queued_hydration_shows),
    )
}

/// Formats restore summary message after Tier 2 Full Database restore.
pub fn format_db_restore_summary(summary: &DatabaseRestoreSummary) -> String {
    let overlay_note = match &summary.user_overlay_summary {
        Some(overlay) => format!(
            " + overlaid {} shows & {} watched episodes from Tier 1 JSON",
            format_thousands(overlay.restored_watchlist_shows),
            format_thousands(overlay.restored_watched_episodes)
        ),
        None => String::new(),
    };
    format!(
        "Full database restored ({} decompressed from {} compressed){overlay_note}.",
        format_bytes(summary.restored_db_bytes),
        format_bytes(summary.compressed_bytes),
    )
}

#[cfg(target_arch = "wasm32")]
async fn extract_api_error(resp: gloo_net::http::Response) -> String {
    let status = resp.status();
    if let Ok(json) = resp.json::<serde_json::Value>().await {
        if let Some(msg) = json.get("error").and_then(|v| v.as_str()) {
            return msg.to_string();
        }
    }
    format!("HTTP error {status}")
}

#[cfg(target_arch = "wasm32")]
pub async fn fetch_backup_status() -> Result<CloudBackupStatusResponse, String> {
    match Request::get("/api/v1/backup/status").send().await {
        Ok(res) if res.ok() => res
            .json::<CloudBackupStatusResponse>()
            .await
            .map_err(|e| format!("Failed to parse backup status: {e}")),
        Ok(res) => Err(extract_api_error(res).await),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn fetch_backup_status() -> Result<CloudBackupStatusResponse, String> {
    Ok(CloudBackupStatusResponse::default())
}

#[cfg(target_arch = "wasm32")]
pub async fn save_backup_config(
    req: &GoogleDriveConfigUpdateRequest,
) -> Result<CloudBackupStatusResponse, String> {
    let builder = Request::post("/api/v1/backup/config")
        .json(req)
        .map_err(|e| e.to_string())?;
    let res = builder.send().await.map_err(|e| e.to_string())?;
    if res.ok() {
        res.json::<CloudBackupStatusResponse>()
            .await
            .map_err(|e| format!("Failed to parse backup status: {e}"))
    } else {
        Err(extract_api_error(res).await)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn save_backup_config(
    _req: &GoogleDriveConfigUpdateRequest,
) -> Result<CloudBackupStatusResponse, String> {
    Ok(CloudBackupStatusResponse::default())
}

#[cfg(target_arch = "wasm32")]
pub async fn request_google_auth_url() -> Result<String, String> {
    let res = Request::get("/api/v1/backup/google/auth-url")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.ok() {
        let parsed = res
            .json::<GoogleAuthUrlResponse>()
            .await
            .map_err(|e| format!("Failed to parse auth-url response: {e}"))?;
        Ok(parsed.auth_url)
    } else {
        Err(extract_api_error(res).await)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn request_google_auth_url() -> Result<String, String> {
    Ok(String::new())
}

#[cfg(target_arch = "wasm32")]
pub async fn disconnect_google_drive() -> Result<CloudBackupStatusResponse, String> {
    let res = Request::post("/api/v1/backup/google/disconnect")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.ok() {
        res.json::<CloudBackupStatusResponse>()
            .await
            .map_err(|e| format!("Failed to parse disconnect response: {e}"))
    } else {
        Err(extract_api_error(res).await)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn disconnect_google_drive() -> Result<CloudBackupStatusResponse, String> {
    Ok(CloudBackupStatusResponse::default())
}

#[cfg(target_arch = "wasm32")]
pub async fn sync_user_data_request() -> Result<UserSyncResultResponse, String> {
    let res = Request::post("/api/v1/backup/sync")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.ok() {
        res.json::<UserSyncResultResponse>()
            .await
            .map_err(|e| format!("Failed to parse sync response: {e}"))
    } else {
        Err(extract_api_error(res).await)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn sync_user_data_request() -> Result<UserSyncResultResponse, String> {
    Ok(UserSyncResultResponse::default())
}

#[cfg(target_arch = "wasm32")]
pub async fn restore_user_data_request() -> Result<BackupRestoreSummary, String> {
    let res = Request::post("/api/v1/backup/restore")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.ok() {
        res.json::<BackupRestoreSummary>()
            .await
            .map_err(|e| format!("Failed to parse restore response: {e}"))
    } else {
        Err(extract_api_error(res).await)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn restore_user_data_request() -> Result<BackupRestoreSummary, String> {
    Ok(BackupRestoreSummary::default())
}

#[cfg(target_arch = "wasm32")]
pub async fn backup_full_db_request() -> Result<DatabaseSnapshotSummary, String> {
    let res = Request::post("/api/v1/backup/db/sync")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.ok() {
        res.json::<DatabaseSnapshotSummary>()
            .await
            .map_err(|e| format!("Failed to parse DB snapshot response: {e}"))
    } else {
        Err(extract_api_error(res).await)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn backup_full_db_request() -> Result<DatabaseSnapshotSummary, String> {
    Ok(DatabaseSnapshotSummary::default())
}

#[cfg(target_arch = "wasm32")]
pub async fn restore_full_db_request() -> Result<DatabaseRestoreSummary, String> {
    let res = Request::post("/api/v1/backup/db/restore")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.ok() {
        res.json::<DatabaseRestoreSummary>()
            .await
            .map_err(|e| format!("Failed to parse DB restore response: {e}"))
    } else {
        Err(extract_api_error(res).await)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn restore_full_db_request() -> Result<DatabaseRestoreSummary, String> {
    Ok(DatabaseRestoreSummary::default())
}

/// Refreshes App-level `UserSubscriptionsContext` and `WatchlistContext` after restore completes.
#[cfg(target_arch = "wasm32")]
pub async fn refresh_app_user_contexts(
    subs_ctx: Option<crate::components::UserSubscriptionsContext>,
    watchlist_ctx: Option<crate::components::WatchlistContext>,
) {
    if let Some(ctx) = subs_ctx {
        if let Ok(res) = Request::get("/api/v1/config/subscriptions").send().await {
            if res.ok() {
                if let Ok(providers) = res.json::<Vec<shared::models::ProviderInfo>>().await {
                    let enabled = providers
                        .into_iter()
                        .filter(|p| p.is_enabled)
                        .map(|p| p.id)
                        .collect();
                    ctx.0.set(enabled);
                }
            }
        }
    }

    if let Some(ctx) = watchlist_ctx {
        if let Ok(res) = Request::get("/api/v1/watchlist").send().await {
            if res.ok() {
                if let Ok(entries) = res.json::<Vec<shared::models::WatchlistEntry>>().await {
                    let mut set = std::collections::HashSet::with_capacity(entries.len() * 2);
                    for entry in entries {
                        set.insert(entry.show_id);
                        set.insert(entry.title.trim().to_lowercase());
                    }
                    ctx.0.set(set);
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn refresh_app_user_contexts(
    _subs_ctx: Option<crate::components::UserSubscriptionsContext>,
    _watchlist_ctx: Option<crate::components::WatchlistContext>,
) {
}

/// Redirects the top-level browser window to the Google OAuth consent URL.
#[cfg(target_arch = "wasm32")]
pub fn navigate_to_oauth_url(url: &str) {
    if let Some(window) = leptos::web_sys::window() {
        let _ = window.location().set_href(url);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn navigate_to_oauth_url(_url: &str) {}

/// Fetches the latest backup status from the backend and updates `target`.
pub async fn refresh_status_into(target: RwSignal<CloudBackupStatusResponse>) {
    if let Ok(fresh) = fetch_backup_status().await {
        target.set(fresh);
    }
}

/// Builds a partial OAuth credentials update request without overwriting an existing secret when blank.
pub fn build_credentials_request(
    client_id: String,
    client_secret: String,
    allow_empty_client_id: bool,
) -> GoogleDriveConfigUpdateRequest {
    GoogleDriveConfigUpdateRequest {
        client_id: if allow_empty_client_id {
            Some(client_id)
        } else {
            (!client_id.trim().is_empty()).then_some(client_id)
        },
        client_secret: (!client_secret.trim().is_empty()).then_some(client_secret),
        ..Default::default()
    }
}

/// Returns confirmation warning copy and confirm button label for a restore action.
pub fn restore_confirm_copy(kind: RestoreConfirmKind) -> (&'static str, &'static str) {
    match kind {
        RestoreConfirmKind::UserData => (
            "This will replace your current Watchlist, Watch History, and Provider Subscriptions with TellyWatch/tellywatch-backup.json and queue missing shows for hydration.",
            "Confirm Restore User Data",
        ),
        RestoreConfirmKind::FullDatabase => (
            "WARNING: This will replace your entire local SQLite database (tellywatch.db) with TellyWatch/tellywatch.db.gz and overlay your latest Tier 1 user data on top.",
            "Confirm Restore Full DB",
        ),
    }
}
