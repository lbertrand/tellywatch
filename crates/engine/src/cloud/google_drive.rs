use async_trait::async_trait;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use shared::models::EngineError;
use std::path::Path;
use std::time::Duration;

use super::drive_files::{extract_http_error, to_drive_handle, DriveFileMeta};
use super::{encode_form_urlencoded, percent_encode, resumable};
use crate::traits::{
    generate_random_token, CloudDriveProvider, DriveFileHandle, GoogleOAuthTokens,
};

pub const DEFAULT_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const DEFAULT_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const DEFAULT_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
pub const DEFAULT_DRIVE_API_URL: &str = "https://www.googleapis.com/drive/v3";
pub const DEFAULT_DRIVE_UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3";
pub const DEFAULT_CHUNK_SIZE_BYTES: usize = 8 * 1024 * 1024;
const OAUTH_SCOPE: &str =
    "https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email";

#[derive(Debug, Clone)]
pub struct GoogleDriveClient {
    pub(crate) http: Client,
    pub(crate) auth_url: String,
    pub(crate) token_url: String,
    pub(crate) userinfo_url: String,
    pub(crate) drive_api_url: String,
    pub(crate) drive_upload_url: String,
    pub(crate) chunk_size_bytes: usize,
}

#[derive(Debug, Deserialize)]
struct OAuthTokenJson {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default = "default_expires_in")]
    expires_in: u64,
    #[serde(default = "default_token_type")]
    token_type: String,
    #[serde(default)]
    scope: Option<String>,
}

fn default_expires_in() -> u64 {
    3600
}

fn default_token_type() -> String {
    "Bearer".to_string()
}

#[derive(Debug, Deserialize)]
struct OAuthErrorJson {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UserInfoJson {
    #[serde(default)]
    email: Option<String>,
}

impl Default for GoogleDriveClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GoogleDriveClient {
    /// Creates a `GoogleDriveClient` targeting production Google OAuth 2.0 and Drive REST v3 URLs.
    pub fn new() -> Self {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(300))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            http,
            auth_url: DEFAULT_AUTH_URL.to_string(),
            token_url: DEFAULT_TOKEN_URL.to_string(),
            userinfo_url: DEFAULT_USERINFO_URL.to_string(),
            drive_api_url: DEFAULT_DRIVE_API_URL.to_string(),
            drive_upload_url: DEFAULT_DRIVE_UPLOAD_URL.to_string(),
            chunk_size_bytes: DEFAULT_CHUNK_SIZE_BYTES,
        }
    }

    /// Configures a `GoogleDriveClient` reading mock base URL or endpoint overrides from environment variables.
    pub fn from_env() -> Self {
        let mut client = Self::new();
        if let Ok(base) = std::env::var("TELLYWATCH_GOOGLE_MOCK_BASE_URL") {
            let trimmed = base.trim();
            if !trimmed.is_empty() {
                client = client.with_mock_base_url(trimmed);
            }
        }
        if let Ok(v) = std::env::var("TELLYWATCH_GOOGLE_AUTH_URL") {
            if !v.trim().is_empty() {
                client.auth_url = v.trim().trim_end_matches('/').to_string();
            }
        }
        if let Ok(v) = std::env::var("TELLYWATCH_GOOGLE_TOKEN_URL") {
            if !v.trim().is_empty() {
                client.token_url = v.trim().trim_end_matches('/').to_string();
            }
        }
        if let Ok(v) = std::env::var("TELLYWATCH_GOOGLE_USERINFO_URL") {
            if !v.trim().is_empty() {
                client.userinfo_url = v.trim().trim_end_matches('/').to_string();
            }
        }
        if let Ok(v) = std::env::var("TELLYWATCH_GOOGLE_DRIVE_API_URL") {
            if !v.trim().is_empty() {
                client.drive_api_url = v.trim().trim_end_matches('/').to_string();
            }
        }
        if let Ok(v) = std::env::var("TELLYWATCH_GOOGLE_DRIVE_UPLOAD_URL") {
            if !v.trim().is_empty() {
                client.drive_upload_url = v.trim().trim_end_matches('/').to_string();
            }
        }
        if let Ok(v) = std::env::var("TELLYWATCH_GOOGLE_UPLOAD_CHUNK_BYTES") {
            if let Ok(bytes) = v.trim().parse::<usize>() {
                client.chunk_size_bytes = bytes.max(1024);
            }
        }
        client
    }

    /// Configures all OAuth and Drive API endpoints beneath a single mock HTTP server base URL.
    pub fn with_mock_base_url(mut self, base_url: &str) -> Self {
        let base = base_url.trim_end_matches('/');
        self.auth_url = format!("{base}/o/oauth2/v2/auth");
        self.token_url = format!("{base}/token");
        self.userinfo_url = format!("{base}/oauth2/v2/userinfo");
        self.drive_api_url = format!("{base}/drive/v3");
        self.drive_upload_url = format!("{base}/upload/drive/v3");
        self
    }

    pub fn with_chunk_size_bytes(mut self, bytes: usize) -> Self {
        self.chunk_size_bytes = bytes.max(1024);
        self
    }

    pub fn with_auth_url(mut self, url: impl Into<String>) -> Self {
        self.auth_url = url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_token_url(mut self, url: impl Into<String>) -> Self {
        self.token_url = url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_userinfo_url(mut self, url: impl Into<String>) -> Self {
        self.userinfo_url = url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_drive_api_url(mut self, url: impl Into<String>) -> Self {
        self.drive_api_url = url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_drive_upload_url(mut self, url: impl Into<String>) -> Self {
        self.drive_upload_url = url.into().trim_end_matches('/').to_string();
        self
    }

    async fn post_token_form(&self, body: String) -> Result<GoogleOAuthTokens, EngineError> {
        let resp = self
            .http
            .post(&self.token_url)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|e| {
                EngineError::ConnectionFailed(format!("OAuth token request failed: {e}"))
            })?;

        let status = resp.status();
        let text = resp.text().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed reading token body: {e}"))
        })?;

        if !status.is_success() {
            if let Ok(err_json) = serde_json::from_str::<OAuthErrorJson>(&text) {
                let code = err_json.error.unwrap_or_else(|| "oauth_error".to_string());
                let desc = err_json.error_description.unwrap_or(text);
                return Err(EngineError::ConnectionFailed(format!(
                    "HTTP {} {}: {}",
                    status.as_u16(),
                    code,
                    desc
                )));
            }
            return Err(EngineError::ConnectionFailed(format!(
                "HTTP {} OAuth token error: {}",
                status.as_u16(),
                text
            )));
        }

        let parsed: OAuthTokenJson = serde_json::from_str(&text).map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed OAuth token JSON: {e}"))
        })?;

        Ok(GoogleOAuthTokens {
            access_token: parsed.access_token,
            refresh_token: parsed.refresh_token,
            expires_in_secs: parsed.expires_in,
            token_type: parsed.token_type,
            scope: parsed.scope,
        })
    }
}

#[async_trait]
impl CloudDriveProvider for GoogleDriveClient {
    fn build_authorization_url(&self, client_id: &str, redirect_uri: &str, state: &str) -> String {
        let query = encode_form_urlencoded(&[
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("scope", OAUTH_SCOPE),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", state),
        ]);
        format!("{}?{}", self.auth_url, query)
    }

    async fn exchange_authorization_code(
        &self,
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
    ) -> Result<GoogleOAuthTokens, EngineError> {
        let body = encode_form_urlencoded(&[
            ("code", code),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
        ]);
        self.post_token_form(body).await
    }

    async fn refresh_access_token(
        &self,
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
    ) -> Result<GoogleOAuthTokens, EngineError> {
        let body = encode_form_urlencoded(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ]);
        self.post_token_form(body).await
    }

    async fn fetch_account_email(&self, access_token: &str) -> Result<Option<String>, EngineError> {
        let resp = self
            .http
            .get(&self.userinfo_url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .send()
            .await
            .map_err(|e| EngineError::ConnectionFailed(format!("Google userinfo failed: {e}")))?;

        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Google userinfo").await);
        }

        let parsed: UserInfoJson = resp
            .json()
            .await
            .map_err(|e| EngineError::ConnectionFailed(format!("Malformed userinfo JSON: {e}")))?;
        Ok(parsed
            .email
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()))
    }

    async fn upload_json_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        payload_json: &str,
    ) -> Result<DriveFileHandle, EngineError> {
        let (resolved_folder, existing_id) = self
            .resolve_file_for_upload(access_token, folder_id, file_id, file_name)
            .await?;

        let boundary = format!("tellywatch_boundary_{}", generate_random_token());
        let metadata_json = if existing_id.is_some() {
            serde_json::json!({
                "name": file_name,
                "mimeType": "application/json",
            })
        } else {
            serde_json::json!({
                "name": file_name,
                "parents": [&resolved_folder],
                "mimeType": "application/json",
            })
        };

        let body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{}\r\n--{boundary}\r\nContent-Type: application/json\r\n\r\n{}\r\n--{boundary}--\r\n",
            metadata_json, payload_json
        );

        let resp = match existing_id {
            Some(ref id) => {
                let url = format!(
                    "{}/files/{}?uploadType=multipart&fields=id,name,size,modifiedTime",
                    self.drive_upload_url,
                    percent_encode(id)
                );
                self.http
                    .patch(&url)
                    .header(AUTHORIZATION, format!("Bearer {access_token}"))
                    .header(
                        CONTENT_TYPE,
                        format!("multipart/related; boundary={boundary}"),
                    )
                    .body(body)
                    .send()
                    .await
            }
            None => {
                let url = format!(
                    "{}/files?uploadType=multipart&fields=id,name,size,modifiedTime",
                    self.drive_upload_url
                );
                self.http
                    .post(&url)
                    .header(AUTHORIZATION, format!("Bearer {access_token}"))
                    .header(
                        CONTENT_TYPE,
                        format!("multipart/related; boundary={boundary}"),
                    )
                    .body(body)
                    .send()
                    .await
            }
        }
        .map_err(|e| {
            EngineError::ConnectionFailed(format!("Drive multipart upload failed: {e}"))
        })?;

        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Drive multipart upload").await);
        }

        let meta: DriveFileMeta = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed Drive upload JSON: {e}"))
        })?;
        Ok(to_drive_handle(resolved_folder, meta))
    }

    async fn download_json_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
    ) -> Result<Option<(DriveFileHandle, String)>, EngineError> {
        let Some((resolved_folder, meta)) = self
            .resolve_file_for_download(access_token, folder_id, file_id, file_name)
            .await?
        else {
            return Ok(None);
        };

        let url = format!(
            "{}/files/{}?alt=media",
            self.drive_api_url,
            percent_encode(&meta.id)
        );
        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .send()
            .await
            .map_err(|e| EngineError::ConnectionFailed(format!("Drive download failed: {e}")))?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Drive JSON download").await);
        }

        let text = resp.text().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed reading Drive JSON body: {e}"))
        })?;
        Ok(Some((to_drive_handle(resolved_folder, meta), text)))
    }

    async fn upload_resumable_binary_file(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        mime_type: &str,
        source_path: &Path,
    ) -> Result<DriveFileHandle, EngineError> {
        resumable::upload_resumable_binary_file_impl(
            self,
            access_token,
            folder_id,
            file_id,
            file_name,
            mime_type,
            source_path,
        )
        .await
    }

    async fn download_binary_file_to_path(
        &self,
        access_token: &str,
        folder_id: Option<&str>,
        file_id: Option<&str>,
        file_name: &str,
        dest_path: &Path,
    ) -> Result<Option<(DriveFileHandle, u64)>, EngineError> {
        resumable::download_binary_file_to_path_impl(
            self,
            access_token,
            folder_id,
            file_id,
            file_name,
            dest_path,
        )
        .await
    }
}
