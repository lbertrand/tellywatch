#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::settings::{
    format_backup_state_badge, format_bytes, format_db_sync_meta, format_user_sync_meta,
    CloudBackupSection, CloudBackupSectionProps, RestoreConfirmKind, SettingsModalView,
    SettingsModalViewProps,
};
use leptos::prelude::*;
use shared::models::{CloudBackupStatusResponse, CloudBackupSyncState, GoogleDriveConfigSummary};

fn connected_status(state: CloudBackupSyncState) -> CloudBackupStatusResponse {
    CloudBackupStatusResponse {
        state,
        config: GoogleDriveConfigSummary {
            client_id: Some("123456-abc.apps.googleusercontent.com".to_string()),
            has_client_secret: true,
            is_connected: true,
            account_email: Some("user@gmail.com".to_string()),
            folder_name: "TellyWatch".to_string(),
            auto_sync_enabled: true,
            daily_db_snapshot_enabled: true,
        },
        last_user_synced_at: Some("2026-11-18T21:20:00Z".to_string()),
        last_user_show_count: Some(381),
        last_user_episode_count: Some(16_944),
        last_user_payload_bytes: Some(184_320),
        last_db_synced_at: Some("2026-11-18T04:15:00Z".to_string()),
        last_db_snapshot_bytes: Some(432_013_312),
        last_error: None,
        reconnect_required: false,
    }
}

#[test]
fn formatting_helpers_cover_sizes_and_all_sync_states() {
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(184_320), "180 KB");
    assert_eq!(format_bytes(432_013_312), "412 MB");

    let status = connected_status(CloudBackupSyncState::Idle);
    assert_eq!(
        format_user_sync_meta(&status),
        "Last synced: 2026-11-18 21:20:00 UTC • 381 shows, 16,944 episodes (~180 KB)"
    );
    assert_eq!(
        format_db_sync_meta(&status),
        "Last snapshot: 2026-11-18 04:15:00 UTC • 412 MB compressed"
    );

    assert_eq!(
        format_backup_state_badge(CloudBackupSyncState::Disconnected, None, false),
        ("status-idle", "Disconnected".to_string())
    );
    assert_eq!(
        format_backup_state_badge(CloudBackupSyncState::Idle, Some("user@gmail.com"), false),
        ("status-success", "Connected as user@gmail.com".to_string())
    );
    assert_eq!(
        format_backup_state_badge(CloudBackupSyncState::PendingDebounce, None, false),
        ("status-partial", "Sync Scheduled (3s)...".to_string())
    );
    assert_eq!(
        format_backup_state_badge(CloudBackupSyncState::Error, None, true),
        ("status-failed", "Reconnect Required".to_string())
    );
}

#[tokio::test]
async fn cloud_backup_section_renders_all_states_and_confirmation_banners() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let status_sig = RwSignal::new(CloudBackupStatusResponse::default());
            let confirm_sig = RwSignal::new(None::<RestoreConfirmKind>);
            let feedback_sig = RwSignal::new(None::<String>);

            let render = || {
                CloudBackupSection(CloudBackupSectionProps {
                    initial_status: None,
                    status_signal: Some(status_sig),
                    confirm_restore: Some(confirm_sig),
                    action_feedback: Some(feedback_sig),
                })
                .into_view()
                .to_html()
            };

            // 1. Disconnected state
            let html_disc = render();
            assert!(html_disc.contains("Cloud Backup &amp; Sync (Google Drive)"));
            assert!(html_disc.contains("Disconnected"));
            assert!(html_disc.contains("Connect Google Drive"));
            assert!(!html_disc.contains("Sync User Data Now"));

            // 2. Connected Idle state with metrics
            status_sig.set(connected_status(CloudBackupSyncState::Idle));
            let html_conn = render();
            assert!(html_conn.contains("Connected as user@gmail.com"));
            assert!(html_conn.contains("381 shows, 16,944 episodes (~180 KB)"));
            assert!(html_conn.contains("412 MB compressed"));
            assert!(html_conn.contains("Sync User Data Now"));
            assert!(html_conn.contains("Backup Full DB Now"));
            assert!(html_conn.contains("Restore User Data..."));
            assert!(html_conn.contains("Restore Full DB..."));
            assert!(html_conn.contains("Disconnect"));

            // 3. Active operation disables buttons & renders progress indicator
            for busy_state in [
                CloudBackupSyncState::SyncingUserData,
                CloudBackupSyncState::BackingUpDatabase,
                CloudBackupSyncState::RestoringUserData,
                CloudBackupSyncState::RestoringDatabase,
            ] {
                status_sig.set(connected_status(busy_state));
                let html_busy = render();
                assert!(html_busy.contains("cloud-backup-progress"));
                assert!(html_busy.contains("disabled"));
            }

            // 4. Two distinct confirmation banners
            status_sig.set(connected_status(CloudBackupSyncState::Idle));
            confirm_sig.set(Some(RestoreConfirmKind::UserData));
            let html_confirm_user = render();
            assert!(html_confirm_user.contains("Confirm Restore User Data"));
            assert!(html_confirm_user.contains("tellywatch-backup.json"));

            confirm_sig.set(Some(RestoreConfirmKind::FullDatabase));
            let html_confirm_db = render();
            assert!(html_confirm_db.contains("Confirm Restore Full DB"));
            assert!(html_confirm_db.contains("tellywatch.db.gz"));

            // 5. Reconnect-required error state
            let mut err_status = connected_status(CloudBackupSyncState::Error);
            err_status.reconnect_required = true;
            err_status.last_error = Some("invalid_grant: token expired".to_string());
            status_sig.set(err_status);
            confirm_sig.set(None);
            let html_err = render();
            assert!(html_err.contains("Reconnect Required"));
            assert!(html_err.contains("Reconnect Google Drive"));
            assert!(html_err.contains("invalid_grant: token expired"));
        })
        .await;
}

#[tokio::test]
async fn settings_modal_view_mounts_cloud_backup_section_without_tmdb_class_collisions() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let html = SettingsModalView(SettingsModalViewProps {
                api_key: RwSignal::new(String::new()),
                is_submitting: RwSignal::new(false),
                error_message: RwSignal::new(None::<String>),
                on_submit: None,
                on_close: None,
                total_shows: None,
                detailed_shows: None,
                last_synced_at: None,
                sync_outcome: None,
                is_syncing: None,
                sync_error: None,
                cached_images: None,
                total_images: None,
                shows_with_episodes: None,
                on_sync_now: None,
                providers: None,
                on_provider_toggle: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("cloud-backup-section"));
            assert!(html.contains("Cloud Backup &amp; Sync (Google Drive)"));
            assert_eq!(
                html.matches("class=\"form-input settings-input\"").count(),
                1
            );
            assert_eq!(html.matches("settings-btn-primary").count(), 1);
            assert_eq!(html.matches("class=\"settings-error").count(), 1);
        })
        .await;
}
