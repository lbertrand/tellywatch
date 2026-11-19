use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use engine::{is_permanent_auth_error, CloudDriveProvider, GoogleDriveClient};
use shared::models::{DRIVE_DB_SNAPSHOT_FILE_NAME, DRIVE_USER_BACKUP_FILE_NAME};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::RwLock;

#[derive(Clone, Default)]
struct MockFile {
    id: String,
    name: String,
    parent_id: Option<String>,
    is_folder: bool,
    trashed: bool,
    content: Vec<u8>,
}

#[derive(Clone, Default)]
struct UploadSession {
    target_file_id: Option<String>,
    file_name: String,
    parent_id: Option<String>,
    buffer: Vec<u8>,
}

#[derive(Clone, Default)]
struct MockDriveState {
    files: Arc<RwLock<HashMap<String, MockFile>>>,
    sessions: Arc<RwLock<HashMap<String, UploadSession>>>,
    next_id: Arc<AtomicUsize>,
    folder_create_count: Arc<AtomicUsize>,
    chunk_put_count: Arc<AtomicUsize>,
}

impl MockDriveState {
    fn alloc_id(&self, prefix: &str) -> String {
        let n = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        format!("{prefix}-{n}")
    }
}

async fn mock_token(body: String) -> impl IntoResponse {
    if body.contains("refresh_token=revoked_token") {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "invalid_grant",
                "error_description": "Token has been expired or revoked."
            })),
        )
            .into_response();
    }
    if body.contains("grant_type=authorization_code") {
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "access_token": "access-initial",
                "refresh_token": "refresh-persist-1",
                "expires_in": 3600,
                "token_type": "Bearer",
                "scope": "https://www.googleapis.com/auth/drive.file"
            })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "access_token": "access-refreshed",
            "expires_in": 3600,
            "token_type": "Bearer"
        })),
    )
        .into_response()
}

async fn mock_userinfo(headers: HeaderMap) -> impl IntoResponse {
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !auth.starts_with("Bearer access-") {
        return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({ "email": "drive-owner@example.com" })),
    )
        .into_response()
}

async fn mock_list_files(
    State(state): State<MockDriveState>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let q = params.get("q").map(String::as_str).unwrap_or("");
    let files = state.files.read().await;
    let matched: Vec<serde_json::Value> = files
        .values()
        .filter(|f| !f.trashed)
        .filter(|f| {
            if q.contains("application/vnd.google-apps.folder") {
                f.is_folder && q.contains(&format!("'{}'", f.name))
            } else {
                !f.is_folder
                    && q.contains(&format!("'{}'", f.name))
                    && f.parent_id
                        .as_deref()
                        .is_some_and(|pid| q.contains(&format!("'{pid}' in parents")))
            }
        })
        .map(|f| {
            serde_json::json!({
                "id": f.id,
                "name": f.name,
                "size": f.content.len().to_string(),
                "modifiedTime": "2026-11-19T12:00:00Z",
                "trashed": f.trashed
            })
        })
        .collect();

    Json(serde_json::json!({ "files": matched }))
}

async fn mock_create_folder_or_meta(
    State(state): State<MockDriveState>,
    Json(meta): Json<serde_json::Value>,
) -> impl IntoResponse {
    let name = meta
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("unnamed")
        .to_string();
    let is_folder = meta
        .get("mimeType")
        .and_then(|v| v.as_str())
        .is_some_and(|m| m == "application/vnd.google-apps.folder");
    let parent_id = meta
        .get("parents")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let id = if is_folder {
        state.folder_create_count.fetch_add(1, Ordering::SeqCst);
        state.alloc_id("folder")
    } else {
        state.alloc_id("file")
    };
    let file = MockFile {
        id: id.clone(),
        name: name.clone(),
        parent_id,
        is_folder,
        trashed: false,
        content: Vec::new(),
    };
    state.files.write().await.insert(id.clone(), file);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "id": id,
            "name": name,
            "trashed": false
        })),
    )
}

async fn mock_get_file(
    State(state): State<MockDriveState>,
    Path(id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let files = state.files.read().await;
    let Some(file) = files.get(&id) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if params.get("alt").map(String::as_str) == Some("media") {
        return (StatusCode::OK, file.content.clone()).into_response();
    }
    Json(serde_json::json!({
        "id": file.id,
        "name": file.name,
        "size": file.content.len().to_string(),
        "modifiedTime": "2026-11-19T12:00:00Z",
        "trashed": file.trashed
    }))
    .into_response()
}

fn parse_multipart_related(headers: &HeaderMap, body: &[u8]) -> (serde_json::Value, Vec<u8>) {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let boundary = ct.split("boundary=").nth(1).unwrap_or("").trim_matches('"');
    let delim = format!("--{boundary}");
    let body_str = String::from_utf8_lossy(body);
    let parts: Vec<&str> = body_str.split(&delim).collect();
    let meta_part = parts.get(1).copied().unwrap_or("");
    let data_part = parts.get(2).copied().unwrap_or("");
    let meta_json_str = meta_part.split("\r\n\r\n").nth(1).unwrap_or("{}").trim();
    let data_raw = data_part
        .split("\r\n\r\n")
        .nth(1)
        .unwrap_or("")
        .trim_end_matches("\r\n");
    let meta_val = serde_json::from_str(meta_json_str).unwrap_or(serde_json::json!({}));
    (meta_val, data_raw.as_bytes().to_vec())
}

async fn handle_upload_dispatch(
    state: MockDriveState,
    existing_id: Option<String>,
    params: HashMap<String, String>,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    let upload_type = params.get("uploadType").map(String::as_str).unwrap_or("");
    if upload_type == "multipart" {
        let (meta_val, payload) = parse_multipart_related(&headers, &body);
        let id = existing_id.unwrap_or_else(|| state.alloc_id("file"));
        let mut files = state.files.write().await;
        let existing_parent = files.get(&id).and_then(|f| f.parent_id.clone());
        let name = meta_val
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("backup.json")
            .to_string();
        let parent_id = meta_val
            .get("parents")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or(existing_parent);
        let size_str = payload.len().to_string();
        files.insert(
            id.clone(),
            MockFile {
                id: id.clone(),
                name: name.clone(),
                parent_id,
                is_folder: false,
                trashed: false,
                content: payload,
            },
        );
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "id": id,
                "name": name,
                "size": size_str,
                "modifiedTime": "2026-11-19T12:00:00Z"
            })),
        )
            .into_response();
    }

    if upload_type == "resumable" {
        let meta_val: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        let name = meta_val
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("tellywatch.db.gz")
            .to_string();
        let parent_id = meta_val
            .get("parents")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let sess_id = state.alloc_id("sess");
        state.sessions.write().await.insert(
            sess_id.clone(),
            UploadSession {
                target_file_id: existing_id,
                file_name: name,
                parent_id,
                buffer: Vec::new(),
            },
        );
        return (
            StatusCode::OK,
            [(header::LOCATION, format!("/upload/session/{sess_id}"))],
            "",
        )
            .into_response();
    }

    (StatusCode::BAD_REQUEST, "unsupported uploadType").into_response()
}

async fn mock_upload_post(
    State(state): State<MockDriveState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    handle_upload_dispatch(state, None, params, headers, body).await
}

async fn mock_upload_patch(
    State(state): State<MockDriveState>,
    Path(id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    handle_upload_dispatch(state, Some(id), params, headers, body).await
}

async fn mock_resumable_put(
    State(state): State<MockDriveState>,
    Path(sess_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    state.chunk_put_count.fetch_add(1, Ordering::SeqCst);
    let range_hdr = headers
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let (range_part, total_str) = range_hdr
        .strip_prefix("bytes ")
        .and_then(|s| s.split_once('/'))
        .unwrap_or(("0-0", "0"));
    let total: usize = total_str.parse().unwrap_or(0);
    let (start_str, end_str) = range_part.split_once('-').unwrap_or(("0", "0"));
    let start: usize = start_str.parse().unwrap_or(0);
    let end: usize = end_str.parse().unwrap_or(0);

    let mut sessions = state.sessions.write().await;
    let Some(sess) = sessions.get_mut(&sess_id) else {
        return (StatusCode::NOT_FOUND, "session missing").into_response();
    };
    if sess.buffer.len() < start + body.len() {
        sess.buffer.resize(start + body.len(), 0);
    }
    sess.buffer[start..start + body.len()].copy_from_slice(&body);

    if end + 1 < total {
        return (
            StatusCode::PERMANENT_REDIRECT,
            [(header::RANGE, format!("bytes=0-{end}"))],
            "",
        )
            .into_response();
    }

    let finished = sessions.remove(&sess_id).unwrap();
    let id = finished
        .target_file_id
        .unwrap_or_else(|| state.alloc_id("dbfile"));
    let size_str = finished.buffer.len().to_string();
    let mut files = state.files.write().await;
    let existing_parent = files.get(&id).and_then(|f| f.parent_id.clone());
    files.insert(
        id.clone(),
        MockFile {
            id: id.clone(),
            name: finished.file_name.clone(),
            parent_id: finished.parent_id.or(existing_parent),
            is_folder: false,
            trashed: false,
            content: finished.buffer,
        },
    );

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "id": id,
            "name": finished.file_name,
            "size": size_str,
            "modifiedTime": "2026-11-19T12:00:00Z"
        })),
    )
        .into_response()
}

async fn start_mock_google_server() -> (String, MockDriveState, tokio::task::JoinHandle<()>) {
    let state = MockDriveState::default();
    let app = Router::new()
        .route("/token", post(mock_token))
        .route("/oauth2/v2/userinfo", get(mock_userinfo))
        .route(
            "/drive/v3/files",
            get(mock_list_files).post(mock_create_folder_or_meta),
        )
        .route("/drive/v3/files/{id}", get(mock_get_file))
        .route("/upload/drive/v3/files", post(mock_upload_post))
        .route("/upload/drive/v3/files/{id}", patch(mock_upload_patch))
        .route("/upload/session/{sess_id}", put(mock_resumable_put))
        .with_state(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), state, handle)
}

#[tokio::test]
async fn google_drive_client_oauth_multipart_stale_id_and_chunked_resumable_roundtrip() {
    let (base_url, state, _server) = start_mock_google_server().await;
    let client = GoogleDriveClient::new()
        .with_mock_base_url(&base_url)
        .with_chunk_size_bytes(256 * 1024);

    // 1. OAuth authorization URL parameters
    let auth_url = client.build_authorization_url(
        "client-id-1",
        "http://127.0.0.1:9090/api/v1/backup/google/callback",
        "csrf-xyz",
    );
    assert!(auth_url.starts_with(&format!("{base_url}/o/oauth2/v2/auth?")));
    assert!(auth_url.contains("drive.file"));
    assert!(auth_url.contains("userinfo.email"));
    assert!(auth_url.contains("access_type=offline"));
    assert!(auth_url.contains("prompt=consent"));
    assert!(auth_url.contains("state=csrf-xyz"));

    // 2. Code exchange, refresh, userinfo, and invalid_grant detection
    let tokens = client
        .exchange_authorization_code("cid", "csec", "auth-code-1", "http://127.0.0.1:9090/cb")
        .await
        .unwrap();
    assert_eq!(tokens.access_token, "access-initial");
    assert_eq!(tokens.refresh_token.as_deref(), Some("refresh-persist-1"));

    let email = client
        .fetch_account_email(&tokens.access_token)
        .await
        .unwrap();
    assert_eq!(email.as_deref(), Some("drive-owner@example.com"));

    let refreshed = client
        .refresh_access_token("cid", "csec", "refresh-persist-1")
        .await
        .unwrap();
    assert_eq!(refreshed.access_token, "access-refreshed");

    let revoked_err = client
        .refresh_access_token("cid", "csec", "revoked_token")
        .await
        .unwrap_err();
    assert!(is_permanent_auth_error(&revoked_err));

    // 3. Multipart JSON create + update + folder reuse + stale cached file_id 404 fallback
    let h1 = client
        .upload_json_file(
            &refreshed.access_token,
            None,
            None,
            DRIVE_USER_BACKUP_FILE_NAME,
            r#"{"v":1}"#,
        )
        .await
        .unwrap();
    assert_eq!(state.folder_create_count.load(Ordering::SeqCst), 1);

    // Update using valid file_id + stale folder check works & reuses folder
    let h2 = client
        .upload_json_file(
            &refreshed.access_token,
            Some(&h1.folder_id),
            Some("stale-missing-file-id"),
            DRIVE_USER_BACKUP_FILE_NAME,
            r#"{"v":2}"#,
        )
        .await
        .unwrap();
    assert_eq!(h2.file_id, h1.file_id);
    assert_eq!(state.folder_create_count.load(Ordering::SeqCst), 1);

    let (dl_handle, dl_json) = client
        .download_json_file(
            &refreshed.access_token,
            None,
            Some("stale-missing-file-id"),
            DRIVE_USER_BACKUP_FILE_NAME,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dl_handle.file_id, h1.file_id);
    assert_eq!(dl_json, r#"{"v":2}"#);

    // 4. Multi-chunk resumable binary upload (700 KiB @ 256 KiB chunks = 3 PUTs) & disk download
    let dir = TempDir::new().unwrap();
    let src_bin = dir.path().join("upload.db.gz");
    let dst_bin = dir.path().join("downloaded.db.gz");
    let payload: Vec<u8> = (0..(700 * 1024)).map(|i| (i % 251) as u8).collect();
    tokio::fs::write(&src_bin, &payload).await.unwrap();

    let db_handle = client
        .upload_resumable_binary_file(
            &refreshed.access_token,
            Some(&h1.folder_id),
            None,
            DRIVE_DB_SNAPSHOT_FILE_NAME,
            "application/gzip",
            &src_bin,
        )
        .await
        .unwrap();
    assert_eq!(state.chunk_put_count.load(Ordering::SeqCst), 3);
    assert_eq!(db_handle.size_bytes, Some(payload.len() as u64));

    let (_dl_db_handle, written) = client
        .download_binary_file_to_path(
            &refreshed.access_token,
            None,
            None,
            DRIVE_DB_SNAPSHOT_FILE_NAME,
            &dst_bin,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(written, payload.len() as u64);
    let downloaded_bytes = tokio::fs::read(&dst_bin).await.unwrap();
    assert_eq!(downloaded_bytes, payload);
}
