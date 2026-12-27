use std::collections::HashMap;
use std::time::Duration;

use shared::models::EngineError;

use crate::pure::daily_export::{format_rfc3339, parse_rfc3339_to_timestamp};
use crate::pure::xmltv::{XmltvParser, XmltvProgramme};
use crate::traits::EpgStore;

pub const DEFAULT_UK_XMLTV_EPG_URL: &str = "https://www.open-epg.com/files/unitedkingdom.xml.gz";
pub const DEFAULT_UK_FREEVIEW_EPG_URL: &str =
    "https://raw.githubusercontent.com/dp247/Freeview-EPG/master/epg.xml";
pub const DEFAULT_EPG_TIMEOUT_SECS: u64 = 30;
pub const EPG_COOLDOWN_SECS: u64 = 86_400; // 24 hours

/// Returns the default UK XMLTV EPG feed bundle (Open-EPG for Sky/U&Alibi + 7-day Freeview EPG).
pub fn default_uk_epg_urls() -> Vec<String> {
    vec![
        DEFAULT_UK_XMLTV_EPG_URL.to_string(),
        DEFAULT_UK_FREEVIEW_EPG_URL.to_string(),
    ]
}

/// HTTP client for fetching and syncing UK XMLTV EPG feeds (`.xml` or `.xml.gz`).
#[derive(Debug, Clone)]
pub struct XmltvEpgClient {
    client: reqwest::Client,
    default_urls: Vec<String>,
}

impl Default for XmltvEpgClient {
    fn default() -> Self {
        Self::new()
    }
}

impl XmltvEpgClient {
    /// Creates a new `XmltvEpgClient` with default timeout and built-in UK XMLTV URLs.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_EPG_TIMEOUT_SECS))
            .user_agent(concat!("tellywatch/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        Self {
            client,
            default_urls: default_uk_epg_urls(),
        }
    }

    /// Sets a custom `reqwest::Client`.
    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Sets a custom default XMLTV EPG feed URL (useful for testing or custom deployments).
    pub fn with_default_url(mut self, url: impl Into<String>) -> Self {
        let u = url.into();
        self.default_urls = if u.trim().is_empty() {
            Vec::new()
        } else {
            vec![u]
        };
        self
    }

    /// Sets a custom list of default XMLTV EPG feed URLs.
    pub fn with_default_urls(mut self, urls: Vec<String>) -> Self {
        self.default_urls = urls
            .into_iter()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .collect();
        self
    }

    /// Returns the primary configured default XMLTV EPG feed URL.
    pub fn default_url(&self) -> &str {
        self.default_urls.first().map(String::as_str).unwrap_or("")
    }

    /// Returns all configured default XMLTV EPG feed URLs.
    pub fn default_urls(&self) -> &[String] {
        &self.default_urls
    }

    /// Resolves the effective XMLTV EPG feed URLs for `region`, supporting comma/newline-separated overrides.
    pub fn resolve_epg_urls(&self, override_url: Option<&str>, region: &str) -> Vec<String> {
        if let Some(raw) = override_url.map(str::trim).filter(|u| !u.is_empty()) {
            let parsed: Vec<String> = raw
                .split([',', '\n'])
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .map(ToString::to_string)
                .collect();
            if !parsed.is_empty() {
                return parsed;
            }
        }
        let region_trimmed = region.trim();
        if region_trimmed.eq_ignore_ascii_case("GB") || region_trimmed.eq_ignore_ascii_case("UK") {
            return self
                .default_urls
                .iter()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty())
                .collect();
        }
        Vec::new()
    }

    /// Resolves the primary effective XMLTV EPG feed URL for `region`, preferring an explicit override.
    pub fn resolve_epg_url(&self, override_url: Option<&str>, region: &str) -> Option<String> {
        self.resolve_epg_urls(override_url, region)
            .into_iter()
            .next()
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

    /// Syncs one or more UK XMLTV EPG feeds into `store` with a 24-hour cooldown unless `force` is true.
    /// Individual feed failures are logged and isolated so healthy feeds still update the cache;
    /// if all feeds fail or yield 0 programmes, any existing cache is preserved intact.
    pub async fn sync_epg_feeds(
        &self,
        urls: &[String],
        store: &dyn EpgStore,
        force: bool,
    ) -> Result<usize, EngineError> {
        let cleaned_urls: Vec<String> = urls
            .iter()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .collect();
        if cleaned_urls.is_empty() {
            return Ok(0);
        }

        let joined_source = cleaned_urls.join(",");
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let existing_meta = store.get_epg_sync_metadata().await?;
        if !force {
            if let Some(ref meta) = existing_meta {
                if meta.source_url == joined_source && meta.programme_count > 0 {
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

        let mut merged: Vec<XmltvProgramme> = Vec::new();
        let mut index_by_key: HashMap<(String, String, String, String), usize> = HashMap::new();
        let mut any_succeeded = false;
        let mut last_error: Option<EngineError> = None;

        for url in &cleaned_urls {
            match self.fetch_programmes(url).await {
                Ok(progs) => {
                    any_succeeded = true;
                    for p in progs {
                        let key = (
                            p.channel_name.clone(),
                            p.uk_air_date.clone(),
                            p.uk_air_time.clone(),
                            p.normalized_title.clone(),
                        );
                        if let Some(&idx) = index_by_key.get(&key) {
                            if epg_programme_score(&p) > epg_programme_score(&merged[idx]) {
                                merged[idx] = p;
                            }
                        } else {
                            index_by_key.insert(key, merged.len());
                            merged.push(p);
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("UK XMLTV EPG feed warning ({url}): {e}");
                    last_error = Some(e);
                }
            }
        }

        if !any_succeeded {
            return Err(last_error.unwrap_or_else(|| {
                EngineError::ConnectionFailed("All XMLTV EPG feeds failed".to_string())
            }));
        }

        if merged.is_empty()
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
            .replace_epg_programmes(&joined_source, &merged, &now_iso)
            .await
    }

    /// Syncs a UK XMLTV EPG feed (or comma-separated feed list) into `store` with a 24-hour cooldown unless `force` is true.
    pub async fn sync_epg_feed(
        &self,
        url: &str,
        store: &dyn EpgStore,
        force: bool,
    ) -> Result<usize, EngineError> {
        let urls: Vec<String> = url
            .split([',', '\n'])
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(ToString::to_string)
            .collect();
        self.sync_epg_feeds(&urls, store, force).await
    }
}

fn epg_programme_score(p: &XmltvProgramme) -> (u8, usize) {
    let has_nums = u8::from(p.season_number.is_some() && p.episode_number.is_some());
    let desc_len = p.description.as_deref().map_or(0, str::len);
    (has_nums, desc_len)
}
