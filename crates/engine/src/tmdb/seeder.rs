pub use crate::pure::daily_export::DailyExportParser;
use crate::pure::daily_export::{
    format_date_tmdb, format_rfc3339, parse_rfc3339_to_timestamp, yesterday_timestamp,
};
use crate::traits::CatalogStore;
pub use crate::traits::TmdbSeeder;
use async_trait::async_trait;
use flate2::read::GzDecoder;
use shared::models::{CatalogSyncMetadata, EngineError, SyncOutcome};
use std::io::{BufRead, BufReader, Cursor};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_TMDB_EXPORTS_BASE_URL: &str = "http://files.tmdb.org";
pub const DEFAULT_TIMEOUT_SECS: u64 = 15;
pub const COOLDOWN_SECS: u64 = 86_400; // 24 hours

struct SyncGuard(Arc<AtomicBool>);

impl Drop for SyncGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Production TMDB cumulative snapshot seeder worker implementing `TmdbSeeder`.
#[derive(Clone)]
pub struct TmdbExportSeeder {
    client: reqwest::Client,
    base_url: String,
    clock: Option<Arc<dyn Fn() -> u64 + Send + Sync>>,
    is_syncing: Arc<AtomicBool>,
}

impl Default for TmdbExportSeeder {
    fn default() -> Self {
        Self::new()
    }
}

impl TmdbExportSeeder {
    /// Creates a new `TmdbExportSeeder` with default configuration.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .user_agent(concat!("tellywatch/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TMDB_EXPORTS_BASE_URL.to_string(),
            clock: None,
            is_syncing: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Overrides the base URL (useful for testing against local mock servers).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets a custom `reqwest::Client`.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Sets a custom request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent(concat!("tellywatch/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        self
    }

    /// Injects a custom clock returning unix timestamp seconds (useful for deterministic tests).
    pub fn with_clock<F: Fn() -> u64 + Send + Sync + 'static>(mut self, clock: F) -> Self {
        self.clock = Some(Arc::new(clock));
        self
    }

    /// Returns the configured exports base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns true if catalog synchronization is actively running.
    pub fn is_syncing(&self) -> bool {
        self.is_syncing.load(Ordering::SeqCst)
    }

    fn current_timestamp(&self) -> u64 {
        if let Some(ref clock_fn) = self.clock {
            clock_fn()
        } else {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        }
    }

    fn format_export_url(&self, date_str: &str) -> String {
        format!(
            "{}/p/exports/tv_series_ids_{date_str}.json.gz",
            self.base_url.trim_end_matches('/')
        )
    }
}

#[async_trait]
impl TmdbSeeder for TmdbExportSeeder {
    fn is_syncing(&self) -> bool {
        self.is_syncing.load(Ordering::SeqCst)
    }

    async fn sync_catalog(
        &self,
        store: &dyn CatalogStore,
        force: bool,
    ) -> Result<SyncOutcome, EngineError> {
        if self
            .is_syncing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(EngineError::Conflict(
                "Catalog synchronization already in progress".to_string(),
            ));
        }
        let _guard = SyncGuard(self.is_syncing.clone());

        let now = self.current_timestamp();
        let now_rfc3339 = format_rfc3339(now);
        let stats = store.get_catalog_stats().await?;

        // 24-hour cooldown check: skip downloading if last sync was < 24h ago, unforced, and catalog has shows
        if !force && stats.total_shows > 0 {
            if let Some(meta) = store.get_sync_metadata().await? {
                if matches!(meta.outcome, SyncOutcome::Success) {
                    if let Some(last_sync) = parse_rfc3339_to_timestamp(&meta.last_synced_at) {
                        if now.saturating_sub(last_sync) < COOLDOWN_SECS {
                            tracing::info!(
                                "TMDB catalog sync skipped: last successful sync occurred within 24-hour cooldown window"
                            );
                            return Ok(SyncOutcome::Success);
                        }
                    }
                }
            }
        }

        let today_date = format_date_tmdb(now);
        let yesterday_date = format_date_tmdb(yesterday_timestamp(now));

        let today_url = self.format_export_url(&today_date);
        let yesterday_url = self.format_export_url(&yesterday_date);

        // Smart date fallback: try today's snapshot, fallback to yesterday on 404 or 403 (S3 AccessDenied for ungenerated objects)
        let today_result = self.client.get(&today_url).send().await;

        let (response, used_fallback) = match today_result {
            Ok(resp)
                if resp.status() == reqwest::StatusCode::NOT_FOUND
                    || resp.status() == reqwest::StatusCode::FORBIDDEN =>
            {
                tracing::info!(
                    "Today's snapshot returned {} ({today_url}); falling back to yesterday's snapshot ({yesterday_url})",
                    resp.status()
                );
                match self.client.get(&yesterday_url).send().await {
                    Ok(yesterday_resp) => (yesterday_resp, true),
                    Err(network_error) => {
                        let err_msg = format!("Network disconnected while fetching yesterday snapshot: {network_error}");
                        tracing::warn!("{err_msg}");
                        let outcome = SyncOutcome::Failed(err_msg);
                        let meta = CatalogSyncMetadata {
                            last_synced_at: now_rfc3339,
                            outcome: outcome.clone(),
                            total_synced: stats.total_shows,
                        };
                        let _ = store.set_sync_metadata(&meta).await;
                        return Ok(outcome);
                    }
                }
            }
            Ok(resp) => (resp, false),
            Err(network_error) => {
                let err_msg =
                    format!("Network disconnected while fetching TMDB snapshot: {network_error}");
                tracing::warn!("{err_msg}");
                let outcome = SyncOutcome::Failed(err_msg);
                let meta = CatalogSyncMetadata {
                    last_synced_at: now_rfc3339,
                    outcome: outcome.clone(),
                    total_synced: stats.total_shows,
                };
                let _ = store.set_sync_metadata(&meta).await;
                return Ok(outcome);
            }
        };

        let status = response.status();
        if !status.is_success() {
            let err_msg = if used_fallback
                && (status == reqwest::StatusCode::NOT_FOUND
                    || status == reqwest::StatusCode::FORBIDDEN)
            {
                "Snapshot not found: both today and yesterday returned 404/403".to_string()
            } else {
                format!("HTTP error {status} fetching snapshot")
            };
            tracing::warn!("{err_msg}");
            let outcome = SyncOutcome::Failed(err_msg);
            let meta = CatalogSyncMetadata {
                last_synced_at: now_rfc3339,
                outcome: outcome.clone(),
                total_synced: stats.total_shows,
            };
            let _ = store.set_sync_metadata(&meta).await;
            return Ok(outcome);
        }

        let bytes = match response.bytes().await {
            Ok(b) => b,
            Err(read_error) => {
                let err_msg = format!("Failed reading snapshot response body: {read_error}");
                tracing::warn!("{err_msg}");
                let outcome = SyncOutcome::Failed(err_msg);
                let meta = CatalogSyncMetadata {
                    last_synced_at: now_rfc3339,
                    outcome: outcome.clone(),
                    total_synced: stats.total_shows,
                };
                let _ = store.set_sync_metadata(&meta).await;
                return Ok(outcome);
            }
        };

        if bytes.is_empty() {
            let err_msg = "Corrupted snapshot dump: empty payload received".to_string();
            tracing::warn!("{err_msg}");
            let outcome = SyncOutcome::Failed(err_msg);
            let meta = CatalogSyncMetadata {
                last_synced_at: now_rfc3339,
                outcome: outcome.clone(),
                total_synced: stats.total_shows,
            };
            let _ = store.set_sync_metadata(&meta).await;
            return Ok(outcome);
        }

        // Check if payload starts with gzip magic header (0x1f, 0x8b)
        let shows = if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
            let gz_decoder = GzDecoder::new(Cursor::new(&bytes));
            let mut reader = BufReader::new(gz_decoder);
            let mut parsed_shows = Vec::new();
            let mut line = String::new();
            let mut had_read_error = false;

            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break, // EOF reached cleanly
                    Ok(_) => {
                        if let Some(show) = DailyExportParser::parse_line(&line) {
                            parsed_shows.push(show);
                        }
                    }
                    Err(decode_err) => {
                        tracing::warn!("Failed decompressing gzip stream: {decode_err}");
                        had_read_error = true;
                        break;
                    }
                }
            }

            if had_read_error {
                let err_msg = "Corrupted snapshot dump: gzip decompression failed".to_string();
                tracing::warn!("{err_msg}");
                let outcome = SyncOutcome::Failed(err_msg);
                let meta = CatalogSyncMetadata {
                    last_synced_at: now_rfc3339,
                    outcome: outcome.clone(),
                    total_synced: stats.total_shows,
                };
                let _ = store.set_sync_metadata(&meta).await;
                return Ok(outcome);
            }

            parsed_shows
        } else {
            // Uncompressed payload fallback
            let reader = BufReader::new(Cursor::new(&bytes));
            DailyExportParser::parse_reader(reader)
        };

        if shows.is_empty() {
            let err_msg = "Corrupted snapshot dump: no valid show entries parsed".to_string();
            tracing::warn!("{err_msg}");
            let outcome = SyncOutcome::Failed(err_msg);
            let meta = CatalogSyncMetadata {
                last_synced_at: now_rfc3339,
                outcome: outcome.clone(),
                total_synced: stats.total_shows,
            };
            let _ = store.set_sync_metadata(&meta).await;
            return Ok(outcome);
        }

        let total_synced = shows.len() as u64;

        // Smart delta diffing: compare against existing show titles in SQLite
        let existing_titles = store.get_existing_show_titles().await?;
        let shows_to_upsert: Vec<shared::models::ShowSearchResult> = shows
            .into_iter()
            .filter(|show| match existing_titles.get(&show.id) {
                Some(existing_title) => existing_title != &show.title,
                None => true,
            })
            .collect();

        if !shows_to_upsert.is_empty() {
            tracing::info!(
                "TMDB catalog seeder discovered and queued {} new or updated show(s)",
                shows_to_upsert.len()
            );
            store.upsert_shows(&shows_to_upsert).await?;
        }

        let meta = CatalogSyncMetadata {
            last_synced_at: now_rfc3339,
            outcome: SyncOutcome::Success,
            total_synced,
        };
        store.set_sync_metadata(&meta).await?;

        Ok(SyncOutcome::Success)
    }
}
