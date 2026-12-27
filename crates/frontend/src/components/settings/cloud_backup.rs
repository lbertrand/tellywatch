use leptos::prelude::*;
use shared::models::{
    CloudBackupStatusResponse, CloudBackupSyncState, GoogleDriveConfigUpdateRequest,
};

use super::cloud_backup_ops::{
    backup_full_db_request, build_credentials_request, disconnect_google_drive,
    format_backup_state_badge, format_bytes, format_db_restore_summary, format_db_sync_meta,
    format_user_restore_summary, format_user_sync_meta, is_backup_operation_active,
    navigate_to_oauth_url, refresh_app_user_contexts, refresh_status_into, request_google_auth_url,
    restore_confirm_copy, restore_full_db_request, restore_user_data_request, save_backup_config,
    sync_user_data_request, RestoreConfirmKind,
};

#[cfg(target_arch = "wasm32")]
use super::cloud_backup_ops::fetch_backup_status;

/// Settings card implementing Dual-Tier Google Drive OAuth 2.0 backup, auto-sync toggles, and recovery actions.
#[component]
pub fn CloudBackupSection(
    #[prop(optional)] initial_status: Option<CloudBackupStatusResponse>,
    #[prop(optional)] status_signal: Option<RwSignal<CloudBackupStatusResponse>>,
    #[prop(optional)] confirm_restore: Option<RwSignal<Option<RestoreConfirmKind>>>,
    #[prop(optional)] action_feedback: Option<RwSignal<Option<String>>>,
) -> impl IntoView {
    let status = status_signal.unwrap_or_else(|| RwSignal::new(initial_status.unwrap_or_default()));
    let confirm_restore = confirm_restore.unwrap_or_else(|| RwSignal::new(None));
    let action_feedback = action_feedback.unwrap_or_else(|| RwSignal::new(None));

    let initial_cid = status.get_untracked().config.client_id.unwrap_or_default();
    let client_id_input = RwSignal::new(initial_cid);
    let client_secret_input = RwSignal::new(String::new());
    let client_id_dirty = RwSignal::new(false);
    let local_error = RwSignal::new(None::<String>);

    let subs_ctx = use_context::<crate::components::UserSubscriptionsContext>();
    let watchlist_ctx = use_context::<crate::components::WatchlistContext>();

    #[cfg(target_arch = "wasm32")]
    {
        let fetch_once = move || {
            leptos::task::spawn_local(async move {
                if let Ok(fresh) = fetch_backup_status().await {
                    if !client_id_dirty.get_untracked() {
                        if let Some(ref cid) = fresh.config.client_id {
                            client_id_input.set(cid.clone());
                        }
                    }
                    status.set(fresh);
                }
            });
        };
        fetch_once();
        let handle = leptos::prelude::set_interval_with_handle(
            fetch_once,
            std::time::Duration::from_millis(2500),
        );
        on_cleanup(move || {
            if let Ok(h) = handle {
                h.clear();
            }
        });
    }

    let is_busy = Signal::derive(move || is_backup_operation_active(status.get().state));

    let on_save_credentials = move |_| {
        let req = build_credentials_request(
            client_id_input.get_untracked(),
            client_secret_input.get_untracked(),
            true,
        );
        local_error.set(None);
        action_feedback.set(None);

        leptos::task::spawn_local(async move {
            match save_backup_config(&req).await {
                Ok(fresh) => {
                    status.set(fresh);
                    client_secret_input.set(String::new());
                    action_feedback.set(Some("Google OAuth credentials saved.".to_string()));
                }
                Err(err) => local_error.set(Some(err)),
            }
        });
    };

    let on_connect_drive = move |_| {
        let cid = client_id_input.get_untracked();
        let csec = client_secret_input.get_untracked();
        local_error.set(None);
        action_feedback.set(None);

        leptos::task::spawn_local(async move {
            if !cid.trim().is_empty() || !csec.trim().is_empty() {
                let req = build_credentials_request(cid, csec, false);
                match save_backup_config(&req).await {
                    Ok(fresh) => status.set(fresh),
                    Err(err) => {
                        local_error.set(Some(err));
                        return;
                    }
                }
            }
            match request_google_auth_url().await {
                Ok(auth_url) if !auth_url.is_empty() => navigate_to_oauth_url(&auth_url),
                Ok(_) => {}
                Err(err) => local_error.set(Some(err)),
            }
        });
    };

    let on_toggle_auto_sync = move |_| {
        let next = !status.get_untracked().config.auto_sync_enabled;
        local_error.set(None);
        leptos::task::spawn_local(async move {
            let req = GoogleDriveConfigUpdateRequest {
                auto_sync_enabled: Some(next),
                ..Default::default()
            };
            match save_backup_config(&req).await {
                Ok(fresh) => status.set(fresh),
                Err(err) => local_error.set(Some(err)),
            }
        });
    };

    let on_toggle_daily_db = move |_| {
        let next = !status.get_untracked().config.daily_db_snapshot_enabled;
        local_error.set(None);
        leptos::task::spawn_local(async move {
            let req = GoogleDriveConfigUpdateRequest {
                daily_db_snapshot_enabled: Some(next),
                ..Default::default()
            };
            match save_backup_config(&req).await {
                Ok(fresh) => status.set(fresh),
                Err(err) => local_error.set(Some(err)),
            }
        });
    };

    let on_sync_user_now = move |_| {
        local_error.set(None);
        action_feedback.set(None);
        confirm_restore.set(None);
        status.update(|s| s.state = CloudBackupSyncState::SyncingUserData);

        leptos::task::spawn_local(async move {
            match sync_user_data_request().await {
                Ok(res) => {
                    action_feedback.set(Some(format!(
                        "Synced User Data ({} shows, {} episodes, ~{}).",
                        res.watchlist_shows,
                        res.watched_episodes,
                        format_bytes(res.payload_bytes),
                    )));
                }
                Err(err) => local_error.set(Some(err)),
            }
            refresh_status_into(status).await;
        });
    };

    let on_backup_db_now = move |_| {
        local_error.set(None);
        action_feedback.set(None);
        confirm_restore.set(None);
        status.update(|s| s.state = CloudBackupSyncState::BackingUpDatabase);

        leptos::task::spawn_local(async move {
            match backup_full_db_request().await {
                Ok(res) => {
                    action_feedback.set(Some(format!(
                        "Full DB snapshot backed up ({} compressed from {}).",
                        format_bytes(res.compressed_bytes),
                        format_bytes(res.raw_db_bytes),
                    )));
                }
                Err(err) => local_error.set(Some(err)),
            }
            refresh_status_into(status).await;
        });
    };

    let on_confirm_restore_exec = move |_| {
        let Some(kind) = confirm_restore.get_untracked() else {
            return;
        };
        confirm_restore.set(None);
        local_error.set(None);
        action_feedback.set(None);
        status.update(|s| {
            s.state = match kind {
                RestoreConfirmKind::UserData => CloudBackupSyncState::RestoringUserData,
                RestoreConfirmKind::FullDatabase => CloudBackupSyncState::RestoringDatabase,
            };
        });

        leptos::task::spawn_local(async move {
            match kind {
                RestoreConfirmKind::UserData => match restore_user_data_request().await {
                    Ok(summary) => {
                        action_feedback.set(Some(format_user_restore_summary(&summary)));
                        refresh_app_user_contexts(subs_ctx, watchlist_ctx).await;
                    }
                    Err(err) => local_error.set(Some(err)),
                },
                RestoreConfirmKind::FullDatabase => match restore_full_db_request().await {
                    Ok(summary) => {
                        action_feedback.set(Some(format_db_restore_summary(&summary)));
                        refresh_app_user_contexts(subs_ctx, watchlist_ctx).await;
                    }
                    Err(err) => local_error.set(Some(err)),
                },
            }
            refresh_status_into(status).await;
        });
    };

    let on_disconnect = move |_| {
        local_error.set(None);
        action_feedback.set(None);
        confirm_restore.set(None);
        leptos::task::spawn_local(async move {
            match disconnect_google_drive().await {
                Ok(fresh) => {
                    status.set(fresh);
                    action_feedback.set(Some("Disconnected from Google Drive.".to_string()));
                }
                Err(err) => local_error.set(Some(err)),
            }
        });
    };

    view! {
        <section class="cloud-backup-section" aria-label="Cloud Backup and Sync (Google Drive)">
            <div class="settings-api-card">
                <div class="settings-card-header-row">
                    <div class="settings-section-header">
                        <h3 class="settings-section-title">"Cloud Backup & Sync (Google Drive)"</h3>
                        <div class="cloud-backup-status-row">
                            <span class="catalog-status-indicator-label">"Status:"</span>
                            {move || {
                                let current = status.get();
                                let (badge_cls, label) = format_backup_state_badge(
                                    current.state,
                                    current.config.account_email.as_deref(),
                                    current.reconnect_required,
                                );
                                view! {
                                    <span class=format!("catalog-sync-badge cloud-backup-badge {badge_cls}") role="status">
                                        {label}
                                    </span>
                                }
                            }}
                            <span class="cloud-backup-folder-hint">
                                {move || format!("• Folder: My Drive / {}", status.get().config.folder_name)}
                            </span>
                        </div>
                    </div>
                    {move || {
                        let s = status.get();
                        (s.config.is_connected && !s.reconnect_required).then(|| {
                            let busy = is_backup_operation_active(s.state);
                            view! {
                                <button
                                    type="button"
                                    class="cloud-backup-btn cloud-backup-btn-danger cloud-backup-disconnect-btn"
                                    disabled=busy
                                    on:click=on_disconnect
                                >
                                    "Disconnect"
                                </button>
                            }
                        })
                    }}
                </div>

                {move || {
                    let current = status.get();
                    if is_backup_operation_active(current.state) {
                        let (_, label) = format_backup_state_badge(
                            current.state,
                            current.config.account_email.as_deref(),
                            current.reconnect_required,
                        );
                        view! {
                            <div class="cloud-backup-progress" role="status">
                                <span class="spinner" />
                                <span>{label}</span>
                            </div>
                        }.into_any()
                    } else {
                        view! { <span class="cloud-backup-progress-idle" /> }.into_any()
                    }
                }}

                <details
                    class="settings-disclosure"
                    open=move || {
                        let s = status.get();
                        !s.config.is_connected || s.reconnect_required
                    }
                >
                    <summary class="settings-disclosure-summary">
                        <span>"Google OAuth Credentials"</span>
                        <span class="settings-disclosure-pill">
                            {move || {
                                let s = status.get();
                                if s.config.is_connected && !s.reconnect_required {
                                    "Configured"
                                } else {
                                    "Setup required"
                                }
                            }}
                        </span>
                    </summary>
                    <div class="settings-disclosure-body">
                        <div class="cloud-backup-credentials">
                            <div class="cloud-backup-field">
                                <label for="gdrive-client-id-input" class="form-label">"Google OAuth Client ID"</label>
                                <input
                                    id="gdrive-client-id-input"
                                    type="text"
                                    class="form-input cloud-backup-input"
                                    placeholder="123456-abc.apps.googleusercontent.com"
                                    autocomplete="off"
                                    disabled=move || is_busy.get()
                                    prop:value=move || client_id_input.get()
                                    on:input=move |ev| {
                                        client_id_dirty.set(true);
                                        client_id_input.set(event_target_value(&ev));
                                    }
                                />
                            </div>
                            <div class="cloud-backup-field">
                                <label for="gdrive-client-secret-input" class="form-label">"Google OAuth Client Secret"</label>
                                <input
                                    id="gdrive-client-secret-input"
                                    type="password"
                                    class="form-input cloud-backup-input"
                                    placeholder=move || {
                                        if status.get().config.has_client_secret {
                                            "•••••••••••••••• (saved — enter new to replace)"
                                        } else {
                                            "Enter Google OAuth Client Secret..."
                                        }
                                    }
                                    autocomplete="off"
                                    disabled=move || is_busy.get()
                                    prop:value=move || client_secret_input.get()
                                    on:input=move |ev| {
                                        client_secret_input.set(event_target_value(&ev));
                                    }
                                />
                            </div>
                        </div>

                        <div class="cloud-backup-actions">
                            <button
                                type="button"
                                class="cloud-backup-btn cloud-backup-btn-secondary cloud-backup-save-btn"
                                disabled=move || is_busy.get()
                                on:click=on_save_credentials
                            >
                                "Save Credentials"
                            </button>
                            {move || {
                                let s = status.get();
                                let busy = is_backup_operation_active(s.state);
                                (!s.config.is_connected || s.reconnect_required).then(|| {
                                    let btn_label = if s.reconnect_required {
                                        "Reconnect Google Drive"
                                    } else {
                                        "Connect Google Drive"
                                    };
                                    view! {
                                        <button
                                            type="button"
                                            class="cloud-backup-btn cloud-backup-btn-primary cloud-backup-connect-btn"
                                            disabled=busy
                                            on:click=on_connect_drive
                                        >
                                            {btn_label}
                                        </button>
                                    }
                                })
                            }}
                        </div>
                    </div>
                </details>
            </div>

            <div class="settings-api-card">
                <h4 class="settings-card-subheading">"Automatic & Manual Sync"</h4>
                <div class="cloud-backup-tiers">
                    <div class="cloud-backup-tier-row cloud-backup-tier-row--split">
                        <div class="cloud-backup-tier-info">
                            <label class="cloud-backup-checkbox-label">
                                <input
                                    type="checkbox"
                                    class="cloud-backup-checkbox-auto-sync"
                                    disabled=move || is_busy.get()
                                    prop:checked=move || status.get().config.auto_sync_enabled
                                    on:change=on_toggle_auto_sync
                                />
                                <span>"Tier 1: Auto-sync watchlist & watch history (tellywatch-backup.json, 3s)"</span>
                            </label>
                            <div class="cloud-backup-tier-meta cloud-backup-user-meta">
                                {move || format_user_sync_meta(&status.get())}
                            </div>
                        </div>
                        {move || {
                            let s = status.get();
                            let busy = is_backup_operation_active(s.state);
                            (s.config.is_connected && !s.reconnect_required).then(|| view! {
                                <button
                                    type="button"
                                    class="cloud-backup-btn cloud-backup-btn-primary cloud-backup-sync-user-btn"
                                    disabled=busy
                                    on:click=on_sync_user_now
                                >
                                    "Sync User Data Now"
                                </button>
                            })
                        }}
                    </div>

                    <div class="cloud-backup-tier-row cloud-backup-tier-row--split">
                        <div class="cloud-backup-tier-info">
                            <label class="cloud-backup-checkbox-label">
                                <input
                                    type="checkbox"
                                    class="cloud-backup-checkbox-daily-db"
                                    disabled=move || is_busy.get()
                                    prop:checked=move || status.get().config.daily_db_snapshot_enabled
                                    on:change=on_toggle_daily_db
                                />
                                <span>"Tier 2: Daily full SQLite DB snapshot (tellywatch.db.gz)"</span>
                            </label>
                            <div class="cloud-backup-tier-meta cloud-backup-db-meta">
                                {move || format_db_sync_meta(&status.get())}
                            </div>
                        </div>
                        {move || {
                            let s = status.get();
                            let busy = is_backup_operation_active(s.state);
                            (s.config.is_connected && !s.reconnect_required).then(|| view! {
                                <button
                                    type="button"
                                    class="cloud-backup-btn cloud-backup-btn-primary cloud-backup-backup-db-btn"
                                    disabled=busy
                                    on:click=on_backup_db_now
                                >
                                    "Backup Full DB Now"
                                </button>
                            })
                        }}
                    </div>
                </div>
            </div>

            {move || {
                let s = status.get();
                let busy = is_backup_operation_active(s.state);
                (s.config.is_connected && !s.reconnect_required).then(|| view! {
                    <div class="settings-api-card cloud-backup-recovery-card">
                        <div class="settings-card-header-row">
                            <div class="settings-section-header">
                                <h4 class="settings-card-subheading">"Restore from Google Drive"</h4>
                                <p class="settings-section-subtitle">
                                    "Replace local data with your latest Google Drive backup."
                                </p>
                            </div>
                            <div class="cloud-backup-connected-actions">
                                <button
                                    type="button"
                                    class="cloud-backup-btn cloud-backup-btn-secondary cloud-backup-restore-user-btn"
                                    disabled=busy
                                    on:click=move |_| {
                                        action_feedback.set(None);
                                        confirm_restore.set(Some(RestoreConfirmKind::UserData));
                                    }
                                >
                                    "Restore User Data..."
                                </button>
                                <button
                                    type="button"
                                    class="cloud-backup-btn cloud-backup-btn-secondary cloud-backup-restore-db-btn"
                                    disabled=busy
                                    on:click=move |_| {
                                        action_feedback.set(None);
                                        confirm_restore.set(Some(RestoreConfirmKind::FullDatabase));
                                    }
                                >
                                    "Restore Full DB..."
                                </button>
                            </div>
                        </div>

                        {move || {
                            confirm_restore.get().map(|kind| {
                                let (msg, confirm_label) = restore_confirm_copy(kind);
                                view! {
                                    <div class="cloud-backup-confirm-banner" role="alertdialog">
                                        <p class="cloud-backup-confirm-text">{msg}</p>
                                        <div class="cloud-backup-confirm-actions">
                                            <button
                                                type="button"
                                                class="cloud-backup-btn cloud-backup-btn-danger cloud-backup-confirm-btn"
                                                disabled=move || is_busy.get()
                                                on:click=on_confirm_restore_exec
                                            >
                                                {confirm_label}
                                            </button>
                                            <button
                                                type="button"
                                                class="cloud-backup-btn cloud-backup-btn-secondary cloud-backup-cancel-confirm-btn"
                                                on:click=move |_| confirm_restore.set(None)
                                            >
                                                "Cancel"
                                            </button>
                                        </div>
                                    </div>
                                }
                            })
                        }}
                    </div>
                })
            }}

            {move || {
                action_feedback.get().map(|msg| view! {
                    <div class="cloud-backup-feedback" role="status">{msg}</div>
                })
            }}

            {move || {
                local_error.get().or_else(|| status.get().last_error.clone()).map(|err| view! {
                    <div class="cloud-backup-error" role="alert">
                        <span class="error-icon">"⚠️"</span>
                        <span>{err}</span>
                    </div>
                })
            }}
        </section>
    }
}
