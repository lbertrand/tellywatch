use reqwest::header::AUTHORIZATION;
use reqwest::{Response, StatusCode};
use serde::Deserialize;
use shared::models::{EngineError, DRIVE_BACKUP_FOLDER_NAME};

use super::google_drive::GoogleDriveClient;
use super::percent_encode;
use crate::traits::DriveFileHandle;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DriveFileMeta {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) size: Option<String>,
    #[serde(default)]
    pub(crate) modified_time: Option<String>,
    #[serde(default)]
    pub(crate) trashed: bool,
}

#[derive(Debug, Deserialize)]
struct DriveFileListJson {
    #[serde(default)]
    files: Vec<DriveFileMeta>,
}

pub(crate) fn to_drive_handle(folder_id: String, meta: DriveFileMeta) -> DriveFileHandle {
    DriveFileHandle {
        folder_id,
        file_id: meta.id,
        file_name: meta.name,
        size_bytes: meta.size.as_deref().and_then(|s| s.parse::<u64>().ok()),
        modified_time: meta.modified_time,
    }
}

pub(crate) async fn extract_http_error(resp: Response, context: &str) -> EngineError {
    let status = resp.status().as_u16();
    let body = resp.text().await.unwrap_or_default();
    EngineError::ConnectionFailed(format!("HTTP {status} {context}: {body}"))
}

fn escape_drive_query(input: &str) -> String {
    input.replace('\\', "\\\\").replace('\'', "\\'")
}

impl GoogleDriveClient {
    pub(crate) async fn get_file_meta(
        &self,
        access_token: &str,
        file_id: &str,
    ) -> Result<Option<DriveFileMeta>, EngineError> {
        let url = format!(
            "{}/files/{}?fields=id,name,size,modifiedTime,trashed",
            self.drive_api_url,
            percent_encode(file_id)
        );
        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .send()
            .await
            .map_err(|e| {
                EngineError::ConnectionFailed(format!("Drive metadata request failed: {e}"))
            })?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Drive metadata lookup").await);
        }

        let meta: DriveFileMeta = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed Drive metadata JSON: {e}"))
        })?;
        if meta.trashed {
            Ok(None)
        } else {
            Ok(Some(meta))
        }
    }

    pub(crate) async fn find_existing_folder(
        &self,
        access_token: &str,
        cached_folder_id: Option<&str>,
    ) -> Result<Option<String>, EngineError> {
        if let Some(fid) = cached_folder_id.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(meta) = self.get_file_meta(access_token, fid).await? {
                return Ok(Some(meta.id));
            }
        }

        let query = format!(
            "name = '{}' and mimeType = 'application/vnd.google-apps.folder' and trashed = false",
            escape_drive_query(DRIVE_BACKUP_FOLDER_NAME)
        );
        let url = format!("{}/files", self.drive_api_url);
        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .query(&[
                ("q", query.as_str()),
                ("fields", "files(id,name,trashed)"),
                ("spaces", "drive"),
            ])
            .send()
            .await
            .map_err(|e| {
                EngineError::ConnectionFailed(format!("Drive folder query failed: {e}"))
            })?;

        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Drive folder query").await);
        }

        let list: DriveFileListJson = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed Drive folder list JSON: {e}"))
        })?;

        Ok(list.files.into_iter().find(|f| !f.trashed).map(|f| f.id))
    }

    pub(crate) async fn ensure_folder(
        &self,
        access_token: &str,
        cached_folder_id: Option<&str>,
    ) -> Result<String, EngineError> {
        if let Some(id) = self
            .find_existing_folder(access_token, cached_folder_id)
            .await?
        {
            return Ok(id);
        }

        let url = format!("{}/files?fields=id,name", self.drive_api_url);
        let body = serde_json::json!({
            "name": DRIVE_BACKUP_FOLDER_NAME,
            "mimeType": "application/vnd.google-apps.folder",
        });

        let resp = self
            .http
            .post(&url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                EngineError::ConnectionFailed(format!("Drive create folder failed: {e}"))
            })?;

        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Drive create folder").await);
        }

        let created: DriveFileMeta = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed Drive folder response JSON: {e}"))
        })?;
        Ok(created.id)
    }

    pub(crate) async fn find_file_in_folder(
        &self,
        access_token: &str,
        folder_id: &str,
        file_name: &str,
    ) -> Result<Option<DriveFileMeta>, EngineError> {
        let query = format!(
            "name = '{}' and '{}' in parents and trashed = false",
            escape_drive_query(file_name),
            escape_drive_query(folder_id)
        );
        let url = format!("{}/files", self.drive_api_url);
        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .query(&[
                ("q", query.as_str()),
                ("fields", "files(id,name,size,modifiedTime,trashed)"),
                ("spaces", "drive"),
            ])
            .send()
            .await
            .map_err(|e| EngineError::ConnectionFailed(format!("Drive file query failed: {e}")))?;

        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Drive file query").await);
        }

        let list: DriveFileListJson = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed Drive file list JSON: {e}"))
        })?;

        Ok(list.files.into_iter().find(|f| !f.trashed))
    }

    pub(crate) async fn resolve_file_for_upload(
        &self,
        access_token: &str,
        cached_folder_id: Option<&str>,
        cached_file_id: Option<&str>,
        file_name: &str,
    ) -> Result<(String, Option<String>), EngineError> {
        let folder_id = self.ensure_folder(access_token, cached_folder_id).await?;
        if let Some(fid) = cached_file_id.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(meta) = self.get_file_meta(access_token, fid).await? {
                return Ok((folder_id, Some(meta.id)));
            }
        }
        let by_name = self
            .find_file_in_folder(access_token, &folder_id, file_name)
            .await?
            .map(|m| m.id);
        Ok((folder_id, by_name))
    }

    pub(crate) async fn resolve_file_for_download(
        &self,
        access_token: &str,
        cached_folder_id: Option<&str>,
        cached_file_id: Option<&str>,
        file_name: &str,
    ) -> Result<Option<(String, DriveFileMeta)>, EngineError> {
        if let Some(fid) = cached_file_id.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(meta) = self.get_file_meta(access_token, fid).await? {
                let folder_id = cached_folder_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_default();
                return Ok(Some((folder_id, meta)));
            }
        }
        let Some(folder_id) = self
            .find_existing_folder(access_token, cached_folder_id)
            .await?
        else {
            return Ok(None);
        };
        let meta_opt = self
            .find_file_in_folder(access_token, &folder_id, file_name)
            .await?;
        Ok(meta_opt.map(|m| (folder_id, m)))
    }
}
