use reqwest::header::{
    AUTHORIZATION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE,
};
use reqwest::StatusCode;
use shared::models::EngineError;
use std::io::SeekFrom;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufWriter};

use super::drive_files::{extract_http_error, to_drive_handle, DriveFileMeta};
use super::google_drive::GoogleDriveClient;
use super::percent_encode;
use crate::traits::DriveFileHandle;

/// Initiates a Google Drive v3 resumable upload session and streams chunks of `chunk_size_bytes`
/// from `source_path` with bounded memory and `Content-Range` framing.
pub(crate) async fn upload_resumable_binary_file_impl(
    client: &GoogleDriveClient,
    access_token: &str,
    folder_id: Option<&str>,
    file_id: Option<&str>,
    file_name: &str,
    mime_type: &str,
    source_path: &Path,
) -> Result<DriveFileHandle, EngineError> {
    let (resolved_folder, existing_id) = client
        .resolve_file_for_upload(access_token, folder_id, file_id, file_name)
        .await?;

    let mut file = tokio::fs::File::open(source_path).await.map_err(|e| {
        EngineError::DatabaseError(format!(
            "Failed to open snapshot {} for upload: {e}",
            source_path.display()
        ))
    })?;
    let total_size = file
        .metadata()
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to stat upload source: {e}")))?
        .len();

    let session_uri = initiate_resumable_session(
        client,
        access_token,
        &resolved_folder,
        existing_id.as_deref(),
        file_name,
        mime_type,
        total_size,
    )
    .await?;

    if total_size == 0 {
        let resp = client
            .http
            .put(&session_uri)
            .header(CONTENT_LENGTH, "0")
            .header(CONTENT_TYPE, mime_type)
            .send()
            .await
            .map_err(|e| {
                EngineError::ConnectionFailed(format!("Empty resumable PUT failed: {e}"))
            })?;

        if !resp.status().is_success() {
            return Err(extract_http_error(resp, "Resumable empty upload").await);
        }
        let meta: DriveFileMeta = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed resumable upload response: {e}"))
        })?;
        return Ok(to_drive_handle(resolved_folder, meta));
    }

    let chunk_cap = client.chunk_size_bytes.max(1024);
    let mut buffer = vec![0u8; chunk_cap];
    let mut offset: u64 = 0;
    let upload_started = std::time::Instant::now();
    let mut next_log_pct: u64 = 10;
    tracing::info!(
        "Drive resumable upload started for {file_name} ({:.1} MB, chunk={:.1} MB)",
        total_size as f64 / 1_048_576.0,
        chunk_cap as f64 / 1_048_576.0,
    );

    while offset < total_size {
        file.seek(SeekFrom::Start(offset)).await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed seeking upload source: {e}"))
        })?;

        let read_target = ((total_size - offset) as usize).min(chunk_cap);
        let mut filled = 0usize;
        while filled < read_target {
            let n = file
                .read(&mut buffer[filled..read_target])
                .await
                .map_err(|e| {
                    EngineError::ConnectionFailed(format!("Failed reading upload chunk: {e}"))
                })?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled == 0 {
            return Err(EngineError::ConnectionFailed(
                "Unexpected EOF while streaming upload file".to_string(),
            ));
        }

        let chunk_end = offset + (filled as u64) - 1;
        let content_range = format!("bytes {offset}-{chunk_end}/{total_size}");
        let chunk_payload = buffer[..filled].to_vec();

        let resp = client
            .http
            .put(&session_uri)
            .header(CONTENT_TYPE, mime_type)
            .header(CONTENT_LENGTH, filled.to_string())
            .header(CONTENT_RANGE, &content_range)
            .body(chunk_payload)
            .send()
            .await
            .map_err(|e| {
                EngineError::ConnectionFailed(format!("Resumable chunk PUT failed: {e}"))
            })?;

        let status = resp.status();
        if status.as_u16() == 308 {
            if let Some(acked_end) = parse_range_end(resp.headers().get(RANGE)) {
                offset = acked_end.saturating_add(1);
            } else {
                offset = chunk_end.saturating_add(1);
            }
            let pct = ((offset * 100) / total_size).min(100);
            if pct >= next_log_pct {
                tracing::info!(
                    "Drive resumable upload {file_name}: {pct}% ({:.1} / {:.1} MB, {:.1}s)",
                    offset as f64 / 1_048_576.0,
                    total_size as f64 / 1_048_576.0,
                    upload_started.elapsed().as_secs_f64(),
                );
                next_log_pct = ((pct / 10) + 1) * 10;
            }
            continue;
        }

        if !status.is_success() {
            return Err(extract_http_error(resp, "Resumable chunk upload").await);
        }

        let meta: DriveFileMeta = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Malformed Drive resumable final JSON: {e}"))
        })?;
        tracing::info!(
            "Drive resumable upload {file_name}: 100% ({:.1} MB in {:.1}s)",
            total_size as f64 / 1_048_576.0,
            upload_started.elapsed().as_secs_f64(),
        );
        return Ok(to_drive_handle(resolved_folder, meta));
    }

    Err(EngineError::ConnectionFailed(
        "Resumable upload reached end of file without final Drive metadata response".to_string(),
    ))
}

/// Streams a binary Drive file directly to `dest_path` without buffering the whole payload in memory.
pub(crate) async fn download_binary_file_to_path_impl(
    client: &GoogleDriveClient,
    access_token: &str,
    folder_id: Option<&str>,
    file_id: Option<&str>,
    file_name: &str,
    dest_path: &Path,
) -> Result<Option<(DriveFileHandle, u64)>, EngineError> {
    let Some((resolved_folder, meta)) = client
        .resolve_file_for_download(access_token, folder_id, file_id, file_name)
        .await?
    else {
        return Ok(None);
    };

    let url = format!(
        "{}/files/{}?alt=media",
        client.drive_api_url,
        percent_encode(&meta.id)
    );
    let mut resp = client
        .http
        .get(&url)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .send()
        .await
        .map_err(|e| EngineError::ConnectionFailed(format!("Drive binary download failed: {e}")))?;

    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(extract_http_error(resp, "Drive binary download").await);
    }

    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| {
                EngineError::DatabaseError(format!("Failed to create download dir: {e}"))
            })?;
        }
    }

    let out_file = tokio::fs::File::create(dest_path).await.map_err(|e| {
        EngineError::DatabaseError(format!(
            "Failed to create download destination {}: {e}",
            dest_path.display()
        ))
    })?;
    let mut writer = BufWriter::with_capacity(64 * 1024, out_file);
    let mut total_written: u64 = 0;
    let expected_size = meta
        .size
        .as_deref()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n > 0);
    let dl_started = std::time::Instant::now();
    let mut next_log_pct: u64 = 10;
    let mut next_log_bytes: u64 = 50 * 1_048_576;
    if let Some(total) = expected_size {
        tracing::info!(
            "Drive download started for {file_name} ({:.1} MB)",
            total as f64 / 1_048_576.0
        );
    } else {
        tracing::info!("Drive download started for {file_name}");
    }

    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        EngineError::ConnectionFailed(format!("Stream read error during download: {e}"))
    })? {
        writer.write_all(&chunk).await.map_err(|e| {
            EngineError::DatabaseError(format!("Failed writing download chunk: {e}"))
        })?;
        total_written += chunk.len() as u64;
        if let Some(total) = expected_size {
            let pct = ((total_written * 100) / total).min(100);
            if pct >= next_log_pct && pct < 100 {
                tracing::info!(
                    "Drive download {file_name}: {pct}% ({:.1} / {:.1} MB, {:.1}s)",
                    total_written as f64 / 1_048_576.0,
                    total as f64 / 1_048_576.0,
                    dl_started.elapsed().as_secs_f64(),
                );
                next_log_pct = ((pct / 10) + 1) * 10;
            }
        } else if total_written >= next_log_bytes {
            tracing::info!(
                "Drive download {file_name}: {:.1} MB downloaded ({:.1}s)",
                total_written as f64 / 1_048_576.0,
                dl_started.elapsed().as_secs_f64(),
            );
            next_log_bytes += 50 * 1_048_576;
        }
    }

    writer
        .flush()
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed flushing download file: {e}")))?;
    let file = writer.into_inner();
    file.sync_all()
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed syncing download file: {e}")))?;
    tracing::info!(
        "Drive download completed for {file_name} ({:.1} MB in {:.1}s)",
        total_written as f64 / 1_048_576.0,
        dl_started.elapsed().as_secs_f64(),
    );

    Ok(Some((
        to_drive_handle(resolved_folder, meta),
        total_written,
    )))
}

async fn initiate_resumable_session(
    client: &GoogleDriveClient,
    access_token: &str,
    folder_id: &str,
    existing_id: Option<&str>,
    file_name: &str,
    mime_type: &str,
    total_size: u64,
) -> Result<String, EngineError> {
    let resp = match existing_id {
        Some(id) => {
            let url = format!(
                "{}/files/{}?uploadType=resumable&fields=id,name,size,modifiedTime",
                client.drive_upload_url,
                percent_encode(id)
            );
            let meta = serde_json::json!({ "name": file_name, "mimeType": mime_type });
            client
                .http
                .patch(&url)
                .header(AUTHORIZATION, format!("Bearer {access_token}"))
                .header("X-Upload-Content-Type", mime_type)
                .header("X-Upload-Content-Length", total_size.to_string())
                .json(&meta)
                .send()
                .await
        }
        None => {
            let url = format!(
                "{}/files?uploadType=resumable&fields=id,name,size,modifiedTime",
                client.drive_upload_url
            );
            let meta = serde_json::json!({
                "name": file_name,
                "parents": [folder_id],
                "mimeType": mime_type,
            });
            client
                .http
                .post(&url)
                .header(AUTHORIZATION, format!("Bearer {access_token}"))
                .header("X-Upload-Content-Type", mime_type)
                .header("X-Upload-Content-Length", total_size.to_string())
                .json(&meta)
                .send()
                .await
        }
    }
    .map_err(|e| EngineError::ConnectionFailed(format!("Resumable session start failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(extract_http_error(resp, "Resumable session initiation").await);
    }

    let raw_location = resp
        .headers()
        .get(LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            EngineError::ConnectionFailed(
                "Drive resumable session response missing Location header".to_string(),
            )
        })?
        .to_string();

    Ok(resolve_session_url(&client.drive_upload_url, &raw_location))
}

fn resolve_session_url(base_upload_url: &str, location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_string();
    }
    if let Some((scheme, rest)) = base_upload_url.split_once("://") {
        let host = rest.split('/').next().unwrap_or_default();
        let path = if location.starts_with('/') {
            location.to_string()
        } else {
            format!("/{location}")
        };
        return format!("{scheme}://{host}{path}");
    }
    location.to_string()
}

fn parse_range_end(header: Option<&reqwest::header::HeaderValue>) -> Option<u64> {
    let raw = header?.to_str().ok()?.trim();
    let range_spec = raw.strip_prefix("bytes=")?;
    let (_, end_str) = range_spec.split_once('-')?;
    end_str.trim().parse::<u64>().ok()
}
