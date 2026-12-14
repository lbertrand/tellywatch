use std::time::Duration;

use shared::models::EngineError;

use crate::pure::daily_export::{format_rfc3339, parse_rfc3339_to_timestamp};
use crate::pure::xmltv::{XmltvParser, XmltvProgramme};
use crate::traits::EpgStore;

pub const DEFAULT_UK_XMLTV_EPG_URL: &str = "https://www.open-epg.com/files/unitedkingdom.xml.gz";
pub const DEFAULT_EPG_TIMEOUT_SECS: u64 = 30;
pub const EPG_COOLDOWN_SECS: u64 = 86_400; // 24 hours

/// HTTP client for fetching and syncing UK XMLTV EPG feeds (`.xml` or `.xml.gz`).
#[derive(Debug, Clone)]
pub struct XmltvEpgClient {
    client: reqwest::Client,
    default_url: String,
}

impl Default for XmltvEpgClient {
    fn default() -> Self {
        Self::new()
    }
}

impl XmltvEpgClient {
    /// Creates a new `XmltvEpgClient` with default timeout and built-in UK XMLTV URL.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_EPG_TIMEOUT_SECS))
            .user_agent(concat!("tellywatch/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        Self {
            client,
            default_url: DEFAULT_UK_XMLTV_EPG_URL.to_string(),
        }
    }

    /// Sets a custom `reqwest::Client`.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Sets a custom default XMLTV EPG feed URL (useful for testing or custom deployments).
    pub fn with_default_url(mut self, url: impl Into<String>) -> Self {
        self.default_url = url.into();
        self
    }

    /// Returns the configured default XMLTV EPG feed URL.
    pub fn default_url(&self) -> &str {
        &self.default_url
    }

    /// Resolves the effective XMLTV EPG feed URL for `region`, preferring an explicit override.
    pub fn resolve_epg_url(&self, override_url: Option<&str>, region: &str) -> Option<String> {
        if let Some(url) = override_url.map(str::trim).filter(|u| !u.is_empty()) {
            return Some(url.to_string());
        }
        let region_trimmed = region.trim();
        if (region_trimmed.eq_ignore_ascii_case("GB") || region_trimmed.eq_ignore_ascii_case("UK"))
            && !self.default_url.trim().is_empty()
        {
            return Some(self.default_url.trim().to_string());
        }
        None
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

    /// Downloads and parses an XMLTV feed from `url`.
    pub async fn fetch_programmes(&self, url: &str) -> Result<Vec<XmltvProgramme>, EngineError> {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "XMLTV EPG URL must not be empty".to_string(),
            ));
        }

        let resp =
            self.client.get(trimmed).send().await.map_err(|e| {
                EngineError::ConnectionFailed(format!("XMLTV EPG request failed: {e}"))
            })?;

        if !resp.status().is_success() {
            return Err(EngineError::ConnectionFailed(format!(
                "XMLTV EPG feed returned HTTP {}",
                resp.status()
            )));
        }

        if let Some(ct) = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
        {
            if ct.trim().to_ascii_lowercase().starts_with("text/html") {
                return Err(EngineError::ConnectionFailed(
                    "XMLTV EPG feed returned HTML instead of XMLTV data".to_string(),
                ));
            }
        }

        let bytes = resp.bytes().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed to read XMLTV EPG body: {e}"))
        })?;

        XmltvParser::parse_bytes(&bytes).map_err(EngineError::DatabaseError)
    }

    /// Syncs the UK XMLTV EPG feed into `store` with a 24-hour cooldown unless `force` is true.
    pub async fn sync_epg_feed(
        &self,
        url: &str,
        store: &dyn EpgStore,
        force: bool,
    ) -> Result<usize, EngineError> {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return Ok(0);
        }

        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let existing_meta = store.get_epg_sync_metadata().await?;
        if !force {
            if let Some(ref meta) = existing_meta {
                if meta.source_url == trimmed && meta.programme_count > 0 {
                    if let Some(last_secs) = parse_rfc3339_to_timestamp(&meta.last_synced_at) {
                        if now_secs.saturating_sub(last_secs) < EPG_COOLDOWN_SECS {
                            tracing::info!(
                                "UK XMLTV EPG sync skipped: last sync occurred within 24-hour cooldown"
                            );
                            return Ok(meta.programme_count as usize);
                        }
                    }
                }
            }
        }

        let programmes = self.fetch_programmes(trimmed).await?;
        if programmes.is_empty()
            && existing_meta
                .as_ref()
                .is_some_and(|meta| meta.programme_count > 0)
        {
            return Err(EngineError::ConnectionFailed(
                "XMLTV EPG feed contained 0 recognized UK programmes; keeping existing cache"
                    .to_string(),
            ));
        }

        let now_iso = format_rfc3339(now_secs);
        store
            .replace_epg_programmes(trimmed, &programmes, &now_iso)
            .await
    }
}
