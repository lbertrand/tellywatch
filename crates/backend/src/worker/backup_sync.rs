use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::{
    generate_random_token, has_required_drive_scope, is_permanent_auth_error, CloudDriveProvider,
    ConfigStore, UserBackupStore,
};
use shared::models::{
    CloudBackupStatusResponse, CloudBackupSyncState, EngineError, GoogleAuthUrlResponse,
    GoogleDriveConfig, GoogleDriveConfigUpdateRequest,
};
use tokio::sync::{mpsc, watch, Mutex, RwLock};

use super::coordinator::WorkerCoordinator;

const OAUTH_STATE_TTL: Duration = Duration::from_secs(600);

#[derive(Debug, Default)]
pub(crate) struct BackupRuntimeState {
    pub(crate) active_state: Option<CloudBackupSyncState>,
    pub(crate) last_error: Option<String>,
    pub(crate) reconnect_required: bool,
    pub(crate) cached_access_token: Option<(String, Instant)>,
    pub(crate) oauth_states: HashMap<String, (String, Instant)>,
}

pub(crate) type StatsCacheHandle = Arc<RwLock<Option<(Instant, shared::models::CatalogStats)>>>;

/// Orchestrates dual-tier Google Drive backups (3s debounced Tier 1 JSON + Tier 2 full SQLite snapshot/restore).
#[derive(Clone)]
pub struct CloudBackupCoordinator {
    pub(crate) backup_store: Arc<dyn UserBackupStore>,
    pub(crate) drive_provider: Arc<dyn CloudDriveProvider>,
    pub(crate) config_store: Arc<dyn ConfigStore>,
    pub(crate) worker_coordinator: Option<Arc<WorkerCoordinator>>,
    pub(crate) stats_cache: Option<StatsCacheHandle>,
    pub(crate) debounce_duration: Duration,
    pub(crate) sync_lock: Arc<Mutex<()>>,
    pub(crate) runtime: Arc<RwLock<BackupRuntimeState>>,
    dirty_tx: mpsc::UnboundedSender<()>,
    dirty_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<()>>>>,
}

impl CloudBackupCoordinator {
    pub fn new(
        backup_store: Arc<dyn UserBackupStore>,
        drive_provider: Arc<dyn CloudDriveProvider>,
        config_store: Arc<dyn ConfigStore>,
    ) -> Self {
        let (dirty_tx, dirty_rx) = mpsc::unbounded_channel();
        Self {
            backup_store,
            drive_provider,
            config_store,
            worker_coordinator: None,
            stats_cache: None,
            debounce_duration: Duration::from_secs(3),
            sync_lock: Arc::new(Mutex::new(())),
            runtime: Arc::new(RwLock::new(BackupRuntimeState::default())),
            dirty_tx,
            dirty_rx: Arc::new(Mutex::new(Some(dirty_rx))),
        }
    }

    pub fn with_worker_coordinator(mut self, coordinator: Arc<WorkerCoordinator>) -> Self {
        self.worker_coordinator = Some(coordinator);
        self
    }

    pub fn with_stats_cache(mut self, stats_cache: StatsCacheHandle) -> Self {
        self.stats_cache = Some(stats_cache);
        self
    }

    pub fn with_debounce_duration(mut self, duration: Duration) -> Self {
        self.debounce_duration = duration;
        self
    }

    /// Signals that local user state (watchlist, watch history, subscriptions) has changed.
    /// Non-blocking and infallible for HTTP route handlers.
    pub fn notify_user_state_changed(&self) {
        let _ = self.dirty_tx.send(());
    }

    /// Spawns the background debounced Tier 1 sync worker until `shutdown_rx` signals true.
    pub fn spawn_debounce_worker(
        &self,
        mut shutdown_rx: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        let this = self.clone();
        tokio::spawn(async move {
            let Some(mut rx) = this.dirty_rx.lock().await.take() else {
                return;
            };
            let mut deadline: Option<Instant> = None;

            loop {
                if *shutdown_rx.borrow() {
                    break;
                }

                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    msg = rx.recv() => {
                        let Some(()) = msg else {
                            break;
                        };
                        while rx.try_recv().is_ok() {}

                        let cfg = this.config_store.get_google_drive_config().await.unwrap_or_default();
                        let reconnect = this.runtime.read().await.reconnect_required;
                        if cfg.is_connected() && cfg.auto_sync_enabled && !reconnect {
                            let is_idle_lock = this.sync_lock.try_lock().is_ok();
                            if is_idle_lock {
                                let mut rt = this.runtime.write().await;
                                if rt.active_state.is_none() {
                                    rt.active_state = Some(CloudBackupSyncState::PendingDebounce);
                                }
                            }
                            deadline = Some(Instant::now() + this.debounce_duration);
                        }
                    }
                    _ = async {
                        match deadline {
                            Some(d) => tokio::time::sleep_until(tokio::time::Instant::from_std(d)).await,
                            None => std::future::pending::<()>().await,
                        }
                    } => {
                        deadline = None;
                        let cfg = this.config_store.get_google_drive_config().await.unwrap_or_default();
                        let reconnect = this.runtime.read().await.reconnect_required;
                        if cfg.is_connected() && cfg.auto_sync_enabled && !reconnect {
                            let _ = this.sync_user_data_now().await;
                        } else {
                            let mut rt = this.runtime.write().await;
                            if rt.active_state == Some(CloudBackupSyncState::PendingDebounce) {
                                rt.active_state = None;
                            }
                        }
                    }
                }
            }
        })
    }

    /// Returns the secret-redacted backup & connection status.
    pub async fn get_status(&self) -> Result<CloudBackupStatusResponse, EngineError> {
        let cfg = self
            .config_store
            .get_google_drive_config()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let rt = self.runtime.read().await;

        let state = if let Some(active) = rt.active_state {
            active
        } else if rt.reconnect_required {
            CloudBackupSyncState::Error
        } else if !cfg.is_connected() {
            if rt.last_error.is_some() {
                CloudBackupSyncState::Error
            } else {
                CloudBackupSyncState::Disconnected
            }
        } else if rt.last_error.is_some() {
            CloudBackupSyncState::Error
        } else {
            CloudBackupSyncState::Idle
        };

        Ok(CloudBackupStatusResponse {
            state,
            config: cfg.to_summary(),
            last_user_synced_at: cfg.last_user_synced_at.clone(),
            last_user_show_count: cfg.last_user_show_count,
            last_user_episode_count: cfg.last_user_episode_count,
            last_user_payload_bytes: cfg.last_user_payload_bytes,
            last_db_synced_at: cfg.last_db_synced_at.clone(),
            last_db_snapshot_bytes: cfg.last_db_snapshot_bytes,
            last_error: rt.last_error.clone(),
            reconnect_required: rt.reconnect_required,
        })
    }

    /// Updates OAuth client credentials and backup toggles inside `tellywatch.toml`.
    pub async fn update_config(
        &self,
        req: GoogleDriveConfigUpdateRequest,
    ) -> Result<CloudBackupStatusResponse, EngineError> {
        let mut cfg = self
            .config_store
            .get_google_drive_config()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        if let Some(cid) = req.client_id {
            let trimmed = cid.trim().to_string();
            cfg.client_id = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
        }
        if let Some(csec) = req.client_secret {
            let trimmed = csec.trim().to_string();
            if !trimmed.is_empty() {
                cfg.client_secret = Some(trimmed);
            }
        }
        if let Some(auto_sync) = req.auto_sync_enabled {
            cfg.auto_sync_enabled = auto_sync;
        }
        if let Some(daily_db) = req.daily_db_snapshot_enabled {
            cfg.daily_db_snapshot_enabled = daily_db;
        }

        self.config_store
            .set_google_drive_config(&cfg)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        self.get_status().await
    }

    /// Generates an OAuth 2.0 authorization URL and stores a short-lived CSRF `state` token.
    pub async fn create_auth_url(
        &self,
        redirect_uri: &str,
    ) -> Result<GoogleAuthUrlResponse, EngineError> {
        let cfg = self
            .config_store
            .get_google_drive_config()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        if !cfg.has_oauth_client() {
            return Err(EngineError::Conflict(
                "Google OAuth Client ID and Client Secret must be saved before connecting"
                    .to_string(),
            ));
        }

        let client_id = cfg.client_id.unwrap_or_default();
        let state = generate_random_token();
        let auth_url =
            self.drive_provider
                .build_authorization_url(&client_id, redirect_uri, &state);

        let now = Instant::now();
        let mut rt = self.runtime.write().await;
        rt.oauth_states
            .retain(|_, (_, created)| now.duration_since(*created) < OAUTH_STATE_TTL);
        rt.oauth_states
            .insert(state.clone(), (redirect_uri.to_string(), now));

        Ok(GoogleAuthUrlResponse { auth_url, state })
    }

    /// Completes the OAuth 2.0 loopback callback after verifying the CSRF `state` parameter.
    pub async fn handle_oauth_callback(
        &self,
        code: &str,
        state: &str,
    ) -> Result<String, EngineError> {
        let redirect_uri = {
            let mut rt = self.runtime.write().await;
            let now = Instant::now();
            rt.oauth_states
                .retain(|_, (_, created)| now.duration_since(*created) < OAUTH_STATE_TTL);
            let Some((uri, _)) = rt.oauth_states.remove(state) else {
                return Err(EngineError::NotFound(
                    "Invalid or expired OAuth state parameter".to_string(),
                ));
            };
            uri
        };

        let mut cfg = self
            .config_store
            .get_google_drive_config()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let client_id = cfg.client_id.clone().unwrap_or_default();
        let client_secret = cfg.client_secret.clone().unwrap_or_default();
        if client_id.trim().is_empty() || client_secret.trim().is_empty() {
            return Err(EngineError::Conflict(
                "Google OAuth Client ID/Secret not configured".to_string(),
            ));
        }

        let tokens = self
            .drive_provider
            .exchange_authorization_code(&client_id, &client_secret, code, &redirect_uri)
            .await?;

        if !has_required_drive_scope(tokens.scope.as_deref()) {
            let msg = "Google Drive permission was not granted. Please reconnect and tick the Google Drive access checkbox on Google's consent screen.".to_string();
            tracing::warn!("Google Drive OAuth callback rejected: missing drive.file scope");
            let mut rt = self.runtime.write().await;
            rt.last_error = Some(msg.clone());
            return Err(EngineError::Conflict(msg));
        }

        let email = self
            .drive_provider
            .fetch_account_email(&tokens.access_token)
            .await
            .ok()
            .flatten();

        if let Some(rt_tok) = tokens.refresh_token.filter(|s| !s.trim().is_empty()) {
            cfg.refresh_token = Some(rt_tok);
        }
        if cfg
            .refresh_token
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
        {
            return Err(EngineError::ConnectionFailed(
                "Google OAuth response did not include a refresh_token; revoke app access and reconnect with consent".to_string(),
            ));
        }
        cfg.account_email = email.clone();

        self.config_store
            .set_google_drive_config(&cfg)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let ttl = Duration::from_secs(tokens.expires_in_secs.saturating_sub(60).max(30));
        let mut rt = self.runtime.write().await;
        rt.cached_access_token = Some((tokens.access_token, Instant::now() + ttl));
        rt.reconnect_required = false;
        rt.last_error = None;

        let display_name = email.unwrap_or_else(|| "Google Account".to_string());
        tracing::info!("Google Drive connected as {display_name}");
        Ok(display_name)
    }

    /// Clears stored OAuth refresh token, email, and cached Drive file IDs without touching SQLite or Drive files.
    pub async fn disconnect(&self) -> Result<CloudBackupStatusResponse, EngineError> {
        let mut cfg = self
            .config_store
            .get_google_drive_config()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        cfg.refresh_token = None;
        cfg.account_email = None;
        cfg.drive_folder_id = None;
        cfg.drive_user_file_id = None;
        cfg.drive_db_file_id = None;

        self.config_store
            .set_google_drive_config(&cfg)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        {
            let mut rt = self.runtime.write().await;
            rt.cached_access_token = None;
            rt.oauth_states.clear();
            rt.reconnect_required = false;
            rt.last_error = None;
            rt.active_state = None;
        }

        tracing::info!("Google Drive disconnected (local DB and remote Drive backups preserved)");
        self.get_status().await
    }

    pub(crate) async fn require_connected_config(&self) -> Result<GoogleDriveConfig, EngineError> {
        let cfg = self
            .config_store
            .get_google_drive_config()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        if !cfg.is_connected() {
            return Err(EngineError::Conflict(
                "Google Drive is not connected".to_string(),
            ));
        }
        Ok(cfg)
    }

    pub(crate) async fn ensure_access_token(
        &self,
        cfg: &mut GoogleDriveConfig,
        force_refresh: bool,
    ) -> Result<String, EngineError> {
        if !force_refresh {
            if let Some((ref tok, exp)) = self.runtime.read().await.cached_access_token {
                if Instant::now() < exp {
                    return Ok(tok.clone());
                }
            }
        }

        let client_id = cfg.client_id.clone().unwrap_or_default();
        let client_secret = cfg.client_secret.clone().unwrap_or_default();
        let refresh_token = cfg.refresh_token.clone().unwrap_or_default();

        match self
            .drive_provider
            .refresh_access_token(&client_id, &client_secret, &refresh_token)
            .await
        {
            Ok(tokens) => {
                if let Some(new_rt) = tokens.refresh_token.filter(|s| !s.trim().is_empty()) {
                    cfg.refresh_token = Some(new_rt);
                    let _ = self.config_store.set_google_drive_config(cfg).await;
                }
                let ttl = Duration::from_secs(tokens.expires_in_secs.saturating_sub(60).max(30));
                let mut rt = self.runtime.write().await;
                rt.cached_access_token = Some((tokens.access_token.clone(), Instant::now() + ttl));
                rt.reconnect_required = false;
                Ok(tokens.access_token)
            }
            Err(err) => {
                if is_permanent_auth_error(&err) {
                    let mut rt = self.runtime.write().await;
                    rt.cached_access_token = None;
                    rt.reconnect_required = true;
                    rt.last_error = Some(err.to_string());
                }
                Err(err)
            }
        }
    }

    pub(crate) async fn record_outcome_error(&self, err: &EngineError) {
        let mut rt = self.runtime.write().await;
        rt.last_error = Some(err.to_string());
        if is_permanent_auth_error(err) {
            rt.cached_access_token = None;
            rt.reconnect_required = true;
        }
    }

    pub(crate) async fn record_outcome_success(&self) {
        let mut rt = self.runtime.write().await;
        rt.last_error = None;
        rt.reconnect_required = false;
    }

    pub(crate) async fn invalidate_stats_cache(&self) {
        if let Some(ref cache) = self.stats_cache {
            *cache.write().await = None;
        }
    }
}
