use crate::tmdb::client::TmdbClient;
use crate::tmdb::details_parser::parse_unified_payload;
use crate::traits::{ConfigStore, RichShowHydrator};
use async_trait::async_trait;
use shared::models::{EngineError, EpisodeRecord, RichShowDetail, SeasonSummary};
use std::{ops::Deref, sync::Arc, time::Duration};

pub const DEFAULT_TMDB_POSTER_BASE_URL: &str = "https://image.tmdb.org/t/p/w500";
pub const DEFAULT_TMDB_BACKDROP_BASE_URL: &str = "https://image.tmdb.org/t/p/w1280";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HydratedShowPayload {
    pub detail: RichShowDetail,
    pub seasons: Vec<SeasonSummary>,
    pub episodes: Vec<EpisodeRecord>,
}

impl HydratedShowPayload {
    pub fn has_episodes(&self) -> bool {
        !self.episodes.is_empty()
    }
}

impl Deref for HydratedShowPayload {
    type Target = RichShowDetail;
    fn deref(&self) -> &Self::Target {
        &self.detail
    }
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum RichHydrationOutcome {
    Hydrated(HydratedShowPayload),
    Unavailable,
}

impl RichHydrationOutcome {
    pub fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }
    pub fn is_hydrated(&self) -> bool {
        matches!(self, Self::Hydrated(_))
    }
    pub fn detail(&self) -> Option<&RichShowDetail> {
        match self {
            Self::Hydrated(p) => Some(&p.detail),
            Self::Unavailable => None,
        }
    }
    pub fn into_detail(self) -> Option<RichShowDetail> {
        match self {
            Self::Hydrated(p) => Some(p.detail),
            Self::Unavailable => None,
        }
    }
}

/// Unified TMDB show hydrator executing `GET /3/tv/{id}?append_to_response=...`.
#[derive(Clone)]
pub struct TmdbRichHydrator {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) api_key: Option<String>,
    pub(crate) config_store: Option<Arc<dyn ConfigStore>>,
}

impl std::fmt::Debug for TmdbRichHydrator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TmdbRichHydrator({})", self.base_url)
    }
}

impl Default for TmdbRichHydrator {
    fn default() -> Self {
        Self::new()
    }
}

impl From<TmdbClient> for TmdbRichHydrator {
    fn from(c: TmdbClient) -> Self {
        Self::from_tmdb_client(&c)
    }
}

impl TmdbRichHydrator {
    pub fn new() -> Self {
        Self::from_tmdb_client(&TmdbClient::new())
    }

    pub fn from_tmdb_client(c: &TmdbClient) -> Self {
        let (client, base_url, api_key) = (c.client.clone(), c.base_url.clone(), c.api_key.clone());
        let config_store = c.config_store.clone();
        Self {
            client,
            base_url,
            api_key,
            config_store,
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        let client = reqwest::Client::builder().timeout(timeout).build();
        self.client = client.unwrap_or_default();
        self
    }

    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    pub fn with_config_store(mut self, config_store: Arc<dyn ConfigStore>) -> Self {
        self.config_store = Some(config_store);
        self
    }

    pub async fn resolve_api_key(&self) -> Option<String> {
        let inline = self
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty());
        if let Some(k) = inline {
            return Some(k.to_string());
        }
        let key = self
            .config_store
            .as_ref()?
            .get_tmdb_api_key()
            .await
            .ok()??;
        (!key.trim().is_empty()).then(|| key.trim().to_string())
    }

    pub fn build_append_to_response() -> &'static str {
        "external_ids,content_ratings,videos,watch/providers,translations"
    }

    pub async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        let id = show_id.trim();
        if id.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "show_id must not be empty".into(),
            ));
        }
        let key_opt = self.resolve_api_key().await;
        let append = Self::build_append_to_response();
        let base = self.base_url.trim_end_matches('/');
        let pfx = if base.ends_with("/3") { "" } else { "/3" };
        let mut req = self
            .client
            .get(format!("{base}{pfx}/tv/{id}"))
            .header(reqwest::header::ACCEPT, "application/json")
            .query(&[("append_to_response", append)]);

        if let Some(ref key) = key_opt {
            req = if key.starts_with("eyJ") {
                req.header(reqwest::header::AUTHORIZATION, format!("Bearer {key}"))
            } else {
                req.query(&[("api_key", key.as_str())])
            };
        }

        let redact = |e: reqwest::Error| {
            let s = e.to_string();
            key_opt
                .as_deref()
                .map_or(s.clone(), |k| s.replace(k, "[REDACTED]"))
        };

        let resp = req.send().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("TMDB network request failed: {}", redact(e)))
        })?;

        let st = resp.status();
        if st == reqwest::StatusCode::NOT_FOUND {
            return Ok(RichHydrationOutcome::Unavailable);
        }
        if !st.is_success() {
            let msg = format!("TMDB rich hydration failed (HTTP {}: {st})", st.as_u16());
            return Err(EngineError::ConnectionFailed(msg));
        }

        let json: serde_json::Value = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("Failed to parse TMDB JSON: {}", redact(e)))
        })?;

        let payload = parse_unified_payload(&json, id, 0);
        Ok(RichHydrationOutcome::Hydrated(payload))
    }

    pub async fn fetch_season_details(
        &self,
        show_id: &str,
        season_number: u32,
    ) -> Result<Option<(SeasonSummary, Vec<EpisodeRecord>)>, EngineError> {
        let id = show_id.trim();
        if id.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "show_id must not be empty".into(),
            ));
        }
        let key_opt = self.resolve_api_key().await;
        let base = self.base_url.trim_end_matches('/');
        let pfx = if base.ends_with("/3") { "" } else { "/3" };
        let season_url = format!("{base}{pfx}/tv/{id}/season/{season_number}");
        let mut req = self
            .client
            .get(&season_url)
            .header(reqwest::header::ACCEPT, "application/json");

        if let Some(ref key) = key_opt {
            req = if key.starts_with("eyJ") {
                req.header(reqwest::header::AUTHORIZATION, format!("Bearer {key}"))
            } else {
                req.query(&[("api_key", key.as_str())])
            };
        }

        let redact = |e: reqwest::Error| {
            let s = e.to_string();
            key_opt
                .as_deref()
                .map_or(s.clone(), |k| s.replace(k, "[REDACTED]"))
        };

        let resp = req.send().await.map_err(|e| {
            EngineError::ConnectionFailed(format!("TMDB season request failed: {}", redact(e)))
        })?;

        let st = resp.status();
        if st == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !st.is_success() {
            let msg = format!("TMDB season fetch failed (HTTP {}: {st})", st.as_u16());
            return Err(EngineError::ConnectionFailed(msg));
        }

        let json: serde_json::Value = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!(
                "Failed to parse TMDB season JSON: {}",
                redact(e)
            ))
        })?;

        let season_name = json
            .get("name")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                if season_number == 0 {
                    "Specials".to_string()
                } else {
                    format!("Season {season_number}")
                }
            });
        let overview = json
            .get("overview")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        let poster_url = json.get("poster_path").and_then(|p| p.as_str()).map(|p| {
            format!(
                "https://image.tmdb.org/t/p/w500{}",
                p.trim_start_matches('/')
            )
        });

        let mut episodes = Vec::new();
        if let Some(arr) = json.get("episodes").and_then(|v| v.as_array()) {
            for ep in arr {
                let episode_number = ep
                    .get("episode_number")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32;
                let name = ep
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Episode")
                    .to_string();
                let air_date = ep
                    .get("air_date")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let ep_overview = ep
                    .get("overview")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let still_path = ep
                    .get("still_path")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let runtime = ep.get("runtime").and_then(|v| v.as_u64()).map(|v| v as u32);
                episodes.push(EpisodeRecord {
                    show_id: id.to_string(),
                    season_number,
                    episode_number,
                    name,
                    air_date,
                    overview: ep_overview,
                    still_path,
                    runtime,
                });
            }
        }

        let season_summary = SeasonSummary {
            season_number,
            episode_count: episodes.len() as u32,
            name: season_name,
            poster_url,
            overview,
        };

        Ok(Some((season_summary, episodes)))
    }
}

#[async_trait]
impl RichShowHydrator for TmdbRichHydrator {
    async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        self.fetch_unified_show_detail(show_id).await
    }

    async fn fetch_season_details(
        &self,
        show_id: &str,
        season_number: u32,
    ) -> Result<Option<(SeasonSummary, Vec<EpisodeRecord>)>, EngineError> {
        self.fetch_season_details(show_id, season_number).await
    }

    fn season_none_is_authoritative_not_found(&self) -> bool {
        true
    }
}

impl TmdbClient {
    pub fn rich_hydrator(&self) -> TmdbRichHydrator {
        TmdbRichHydrator::from_tmdb_client(self)
    }

    pub async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        self.rich_hydrator()
            .fetch_unified_show_detail(show_id)
            .await
    }
}

#[async_trait]
impl RichShowHydrator for TmdbClient {
    async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        self.fetch_unified_show_detail(show_id).await
    }

    async fn fetch_season_details(
        &self,
        show_id: &str,
        season_number: u32,
    ) -> Result<Option<(SeasonSummary, Vec<EpisodeRecord>)>, EngineError> {
        self.rich_hydrator()
            .fetch_season_details(show_id, season_number)
            .await
    }

    fn season_none_is_authoritative_not_found(&self) -> bool {
        true
    }
}
