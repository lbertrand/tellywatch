use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse};
use axum::Json;
use serde::Deserialize;
use shared::models::{
    CloudBackupStatusResponse, CloudBackupSyncState, EngineError, GoogleDriveConfigUpdateRequest,
};

pub use crate::state::BackupState;

#[derive(Debug, Deserialize)]
pub struct GoogleCallbackQuery {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

fn coordinator_error_response(err: EngineError) -> axum::response::Response {
    let status = match &err {
        EngineError::NotFound(_) => StatusCode::NOT_FOUND,
        EngineError::Conflict(_) => StatusCode::BAD_REQUEST,
        EngineError::ConnectionFailed(_) => StatusCode::BAD_GATEWAY,
        EngineError::DatabaseError(_) | EngineError::MigrationError(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (
        status,
        Json(serde_json::json!({ "error": err.to_string() })),
    )
        .into_response()
}

fn require_coordinator(
    state: &BackupState,
) -> Result<&std::sync::Arc<crate::worker::CloudBackupCoordinator>, (StatusCode, String)> {
    state.backup_coordinator.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "Cloud backup coordinator is not enabled".to_string(),
        )
    })
}

fn coordinator_unavailable_response(
    (status, msg): (StatusCode, String),
) -> axum::response::Response {
    (status, Json(serde_json::json!({ "error": msg }))).into_response()
}

fn resolve_loopback_redirect_uri(headers: &HeaderMap, fallback_port: u16) -> String {
    let port = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|host| {
            let trimmed = host.trim();
            if trimmed.starts_with('[') {
                None
            } else {
                trimmed
                    .rsplit_once(':')
                    .and_then(|(_, p)| p.parse::<u16>().ok())
            }
        })
        .unwrap_or(fallback_port);
    format!("http://127.0.0.1:{port}/api/v1/backup/google/callback")
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// `GET /api/v1/backup/status`
pub async fn get_backup_status_handler(State(state): State<BackupState>) -> impl IntoResponse {
    if let Some(ref coordinator) = state.backup_coordinator {
        return match coordinator.get_status().await {
            Ok(status) => (StatusCode::OK, Json(status)).into_response(),
            Err(err) => coordinator_error_response(err),
        };
    }

    match state.config_store.get_google_drive_config().await {
        Ok(cfg) => {
            let resp = CloudBackupStatusResponse {
                state: if cfg.is_connected() {
                    CloudBackupSyncState::Idle
                } else {
                    CloudBackupSyncState::Disconnected
                },
                config: cfg.to_summary(),
                last_user_synced_at: cfg.last_user_synced_at,
                last_user_show_count: cfg.last_user_show_count,
                last_user_episode_count: cfg.last_user_episode_count,
                last_user_payload_bytes: cfg.last_user_payload_bytes,
                last_db_synced_at: cfg.last_db_synced_at,
                last_db_snapshot_bytes: cfg.last_db_snapshot_bytes,
                last_error: None,
                reconnect_required: false,
            };
            (StatusCode::OK, Json(resp)).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed to read config: {err}") })),
        )
            .into_response(),
    }
}

/// `POST /api/v1/backup/config`
pub async fn update_backup_config_handler(
    State(state): State<BackupState>,
    Json(payload): Json<GoogleDriveConfigUpdateRequest>,
) -> impl IntoResponse {
    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };
    match coordinator.update_config(payload).await {
        Ok(status) => (StatusCode::OK, Json(status)).into_response(),
        Err(err) => coordinator_error_response(err),
    }
}

/// `GET /api/v1/backup/google/auth-url`
pub async fn google_auth_url_handler(
    State(state): State<BackupState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };
    let redirect_uri = resolve_loopback_redirect_uri(&headers, state.bound_port);
    match coordinator.create_auth_url(&redirect_uri).await {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(err) => coordinator_error_response(err),
    }
}

/// `GET /api/v1/backup/google/callback`
pub async fn google_oauth_callback_handler(
    State(state): State<BackupState>,
    Query(query): Query<GoogleCallbackQuery>,
) -> impl IntoResponse {
    if let Some(err) = query.error.as_deref() {
        let escaped = html_escape(err);
        return (
            StatusCode::BAD_REQUEST,
            Html(format!(
                "<!doctype html><html><body><h1>Google OAuth Cancelled</h1><p>{escaped}</p><p><a href=\"/#settings\">Return to TellyWatch Settings</a></p></body></html>"
            )),
        )
            .into_response();
    }

    let Some(code) = query
        .code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Html("<!doctype html><html><body><h1>Invalid OAuth Callback</h1><p>Missing authorization code.</p></body></html>".to_string()),
        )
            .into_response();
    };
    let Some(csrf) = query
        .state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Html("<!doctype html><html><body><h1>Invalid OAuth Callback</h1><p>Missing CSRF state parameter.</p></body></html>".to_string()),
        )
            .into_response();
    };

    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };

    match coordinator.handle_oauth_callback(code, csrf).await {
        Ok(email) => {
            let escaped = html_escape(&email);
            let html = format!(
                r#"<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <meta http-equiv="refresh" content="0;url=/#settings/backup" />
  <title>TellyWatch — Google Drive Connected</title>
</head>
<body style="background:#0B0F19;color:#F8FAFC;font-family:system-ui,sans-serif;padding:2rem;">
  <h1>Google Drive Connected</h1>
  <p>Connected as <strong>{escaped}</strong>. Redirecting back to TellyWatch Settings…</p>
  <p><a href="/#settings/backup" style="color:#818CF8;">Click here if not redirected automatically</a></p>
  <script>window.location.replace('/#settings/backup');</script>
</body>
</html>"#
            );
            (StatusCode::OK, Html(html)).into_response()
        }
        Err(EngineError::Conflict(msg)) => {
            let escaped = html_escape(&msg);
            let html = format!(
                r#"<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <title>TellyWatch — Google Drive Permission Required</title>
</head>
<body style="background:#0B0F19;color:#F8FAFC;font-family:system-ui,sans-serif;padding:2rem;">
  <h1>Google Drive Permission Required</h1>
  <p>{escaped}</p>
  <p><a href="/#settings" style="color:#818CF8;">Return to TellyWatch Settings</a></p>
</body>
</html>"#
            );
            (StatusCode::BAD_REQUEST, Html(html)).into_response()
        }
        Err(EngineError::NotFound(msg)) => {
            let escaped = html_escape(&msg);
            (
                StatusCode::BAD_REQUEST,
                Html(format!(
                    "<!doctype html><html><body><h1>OAuth State Error</h1><p>{escaped}</p><p><a href=\"/#settings\">Return to Settings</a></p></body></html>"
                )),
            )
                .into_response()
        }
        Err(err) => {
            let escaped = html_escape(&err.to_string());
            (
                StatusCode::BAD_GATEWAY,
                Html(format!(
                    "<!doctype html><html><body><h1>OAuth Token Exchange Failed</h1><p>{escaped}</p><p><a href=\"/#settings\">Return to Settings</a></p></body></html>"
                )),
            )
                .into_response()
        }
    }
}

/// `POST /api/v1/backup/google/disconnect`
pub async fn google_disconnect_handler(State(state): State<BackupState>) -> impl IntoResponse {
    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };
    match coordinator.disconnect().await {
        Ok(status) => (StatusCode::OK, Json(status)).into_response(),
        Err(err) => coordinator_error_response(err),
    }
}

/// `POST /api/v1/backup/sync`
pub async fn sync_user_data_handler(State(state): State<BackupState>) -> impl IntoResponse {
    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };
    match coordinator.sync_user_data_now().await {
        Ok(result) => (StatusCode::OK, Json(result)).into_response(),
        Err(err) => coordinator_error_response(err),
    }
}

/// `POST /api/v1/backup/restore`
pub async fn restore_user_data_handler(State(state): State<BackupState>) -> impl IntoResponse {
    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };
    match coordinator.restore_user_data_now().await {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(err) => coordinator_error_response(err),
    }
}

/// `POST /api/v1/backup/db/sync`
pub async fn sync_db_snapshot_handler(State(state): State<BackupState>) -> impl IntoResponse {
    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };
    match coordinator.backup_full_database_now().await {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(err) => coordinator_error_response(err),
    }
}

/// `POST /api/v1/backup/db/restore`
pub async fn restore_db_snapshot_handler(State(state): State<BackupState>) -> impl IntoResponse {
    let coordinator = match require_coordinator(&state) {
        Ok(c) => c,
        Err(err) => return coordinator_unavailable_response(err),
    };
    match coordinator.restore_full_database_now().await {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(err) => coordinator_error_response(err),
    }
}
