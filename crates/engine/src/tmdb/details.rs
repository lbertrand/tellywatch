use crate::pure::{parse_bbfc_rating, ProviderNormalizer};
use crate::shell::tmdb_adapter::map_tmdb_id_to_provider;
use crate::tmdb::client::TmdbClient;
use crate::traits::{ConfigStore, RichShowHydrator};
use async_trait::async_trait;
use shared::models::{
    EngineError, EpisodeRecord, NextEpisodeAirInfo, ProviderDeepLink, RichShowDetail,
    SeasonSummary, TrailerMetadata,
};
use std::{collections::HashSet, ops::Deref, sync::Arc, time::Duration};

pub const MAX_APPENDED_SEASONS: usize = 15;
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

/// Unified 1-call TMDB show hydrator executing `GET /3/tv/{id}?append_to_response=...`.
#[derive(Clone)]
pub struct TmdbRichHydrator {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) api_key: Option<String>,
    pub(crate) config_store: Option<Arc<dyn ConfigStore>>,
    pub(crate) max_seasons: usize,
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
        let (config_store, max_seasons) = (c.config_store.clone(), MAX_APPENDED_SEASONS);
        Self {
            client,
            base_url,
            api_key,
            config_store,
            max_seasons,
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

    pub fn with_season_count(mut self, seasons: usize) -> Self {
        self.max_seasons = seasons.min(MAX_APPENDED_SEASONS);
        self
    }

    pub fn max_seasons(&self) -> usize {
        self.max_seasons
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

    pub fn build_append_to_response(season_count: usize) -> String {
        let mut out = String::from("external_ids,content_ratings,videos,watch/providers");
        for n in 1..=season_count.min(MAX_APPENDED_SEASONS) {
            out.push_str(&format!(",season/{n}"));
        }
        out
    }

    pub async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        self.fetch_unified_show_detail_for_seasons(show_id, self.max_seasons)
            .await
    }

    pub async fn fetch_unified_show_detail_for_seasons(
        &self,
        show_id: &str,
        season_count: usize,
    ) -> Result<RichHydrationOutcome, EngineError> {
        let id = show_id.trim();
        if id.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "show_id must not be empty".into(),
            ));
        }
        let key_opt = self.resolve_api_key().await;
        let append = Self::build_append_to_response(season_count);
        let base = self.base_url.trim_end_matches('/');
        let pfx = if base.ends_with("/3") { "" } else { "/3" };
        let mut req = self
            .client
            .get(format!("{base}{pfx}/tv/{id}"))
            .header(reqwest::header::ACCEPT, "application/json")
            .query(&[("append_to_response", append.as_str())]);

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

        let payload = parse_unified_payload(&json, id, season_count.min(MAX_APPENDED_SEASONS));
        Ok(RichHydrationOutcome::Hydrated(payload))
    }
}

fn clean_str(val: Option<&serde_json::Value>) -> Option<String> {
    let s = val?.as_str()?.trim();
    (!s.is_empty() && s != "none" && s != "null").then(|| s.to_string())
}

fn str_field(obj: &serde_json::Value, key: &str) -> Option<String> {
    clean_str(obj.get(key))
}

fn u32_field(obj: &serde_json::Value, key: &str) -> u32 {
    obj.get(key).and_then(|v| v.as_u64()).unwrap_or(0) as u32
}

fn format_media_url(obj: &serde_json::Value, key: &str, base: &str) -> Option<String> {
    let raw = str_field(obj, key)?;
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Some(raw);
    }
    let (b, r) = (base.trim_end_matches('/'), raw.trim_start_matches('/'));
    Some(format!("{b}/{r}"))
}

fn id_or_str(val: Option<&serde_json::Value>) -> Option<String> {
    let v = val?;
    v.as_i64()
        .filter(|&n| n > 0)
        .map(|n| n.to_string())
        .or_else(|| clean_str(Some(v)))
}

fn parse_unified_payload(
    json: &serde_json::Value,
    fallback_id: &str,
    clamped_seasons: usize,
) -> HydratedShowPayload {
    let ext = json.get("external_ids");
    let mut detail = RichShowDetail {
        id: id_or_str(json.get("id")).unwrap_or_else(|| fallback_id.to_string()),
        release_year: str_field(json, "first_air_date").and_then(|d| d.get(..4)?.parse().ok()),
        overview: str_field(json, "overview"),
        poster_url: format_media_url(json, "poster_path", DEFAULT_TMDB_POSTER_BASE_URL),
        backdrop_url: format_media_url(json, "backdrop_path", DEFAULT_TMDB_BACKDROP_BASE_URL),
        tagline: str_field(json, "tagline"),
        status: str_field(json, "status"),
        bbfc_rating: parse_bbfc_rating(json),
        vote_average: json.get("vote_average").and_then(|v| v.as_f64()),
        popularity: json.get("popularity").and_then(|v| v.as_f64()),
        trailer: parse_youtube_trailer(json),
        next_episode_to_air: parse_next_episode_to_air(json),
        imdb_id: ext.and_then(|e| str_field(e, "imdb_id")),
        tvdb_id: ext.and_then(|e| id_or_str(e.get("tvdb_id"))),
        ..Default::default()
    };
    detail.title = ["name", "original_name", "title"]
        .into_iter()
        .find_map(|k| str_field(json, k))
        .unwrap_or_else(|| detail.id.clone());
    detail.genres = json
        .get("genres")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|i| clean_str(i.get("name").or(Some(i))))
        .collect();
    detail.episode_run_time = json.get("episode_run_time").and_then(|rt| {
        let arr_val = rt
            .as_array()
            .and_then(|a| a.iter().filter_map(|v| v.as_u64()).find(|&n| n > 0));
        arr_val
            .or_else(|| rt.as_u64().filter(|&n| n > 0))
            .map(|n| n as u32)
    });
    (detail.provider_ids, detail.provider_links) = parse_gb_watch_providers(json, &detail.id);
    let (seasons, episodes) = parse_seasons_and_episodes(json, &detail.id, clamped_seasons);
    HydratedShowPayload {
        detail,
        seasons,
        episodes,
    }
}

fn parse_gb_watch_providers(
    json: &serde_json::Value,
    show_id: &str,
) -> (Vec<String>, Vec<ProviderDeepLink>) {
    let wp = json
        .get("watch/providers")
        .or_else(|| json.get("watch_providers"));
    let Some(gb) = wp
        .and_then(|w| w.get("results"))
        .or_else(|| json.get("results"))
        .and_then(|r| r.get("GB"))
    else {
        return (Vec::new(), Vec::new());
    };
    let default_link = str_field(gb, "link")
        .unwrap_or_else(|| format!("https://www.themoviedb.org/tv/{show_id}/watch?locale=GB"));

    let (mut seen, mut ids, mut links) = (HashSet::new(), Vec::new(), Vec::new());
    for entry in ["flatrate", "free", "ads"]
        .into_iter()
        .filter_map(|b| gb.get(b)?.as_array())
        .flatten()
    {
        let raw = str_field(entry, "provider_name").or_else(|| {
            map_tmdb_id_to_provider(u32_field(entry, "provider_id")).map(|(_, n, _)| n.to_string())
        });
        if let Some(c) = raw.as_deref().and_then(ProviderNormalizer::normalize) {
            if seen.insert(c.slug.clone()) {
                let url = str_field(entry, "url")
                    .or_else(|| str_field(entry, "link"))
                    .unwrap_or_else(|| default_link.clone());
                ids.push(c.slug.clone());
                let mut dl = ProviderDeepLink::default();
                (dl.provider_id, dl.provider_name, dl.icon_slug, dl.url) =
                    (c.slug, c.name, c.icon_slug, url);
                links.push(dl);
            }
        }
    }
    (ids, links)
}

fn parse_youtube_trailer(json: &serde_json::Value) -> Option<TrailerMetadata> {
    let results = json.get("videos")?.get("results")?.as_array()?;
    let mut best: Option<(u8, TrailerMetadata)> = None;
    for i in results {
        let is_yt = str_field(i, "site").is_some_and(|s| s.eq_ignore_ascii_case("YouTube"));
        if let (true, Some(key)) = (is_yt, str_field(i, "key")) {
            let vtype = str_field(i, "type").unwrap_or_default();
            let official = i.get("official").and_then(|v| v.as_bool()).unwrap_or(false);
            let name = str_field(i, "name").unwrap_or_else(|| "Trailer".to_string());
            let rank = if vtype.eq_ignore_ascii_case("Trailer") {
                3 + u8::from(official)
            } else if vtype.eq_ignore_ascii_case("Teaser") {
                1 + u8::from(official)
            } else {
                0
            };
            if best.as_ref().is_none_or(|(r, _)| rank > *r) {
                let mut tm = TrailerMetadata::default();
                (tm.key, tm.site, tm.name, tm.official) =
                    (key, "YouTube".to_string(), name, official);
                best = Some((rank, tm));
            }
        }
    }
    best.map(|(_, t)| t)
}

fn parse_next_episode_to_air(json: &serde_json::Value) -> Option<NextEpisodeAirInfo> {
    let next = json.get("next_episode_to_air")?;
    let (s, e) = (
        next.get("season_number")?.as_u64()? as u32,
        next.get("episode_number")?.as_u64()? as u32,
    );
    let (air_date, name) = (
        str_field(next, "air_date")?,
        str_field(next, "name").unwrap_or_else(|| format!("Episode {e}")),
    );
    let mut info = NextEpisodeAirInfo::default();
    (
        info.season_number,
        info.episode_number,
        info.name,
        info.air_date,
    ) = (s, e, name, air_date);
    Some(info)
}

fn parse_seasons_and_episodes(
    json: &serde_json::Value,
    show_id: &str,
    clamped_seasons: usize,
) -> (Vec<SeasonSummary>, Vec<EpisodeRecord>) {
    let max_s = clamped_seasons.min(MAX_APPENDED_SEASONS) as u32;
    let mk_season = |season_number: u32, episode_count: u32, name: String| SeasonSummary {
        season_number,
        episode_count,
        name,
    };
    let mut seasons: Vec<SeasonSummary> = json
        .get("seasons")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let (sn, ec) = (u32_field(s, "season_number"), u32_field(s, "episode_count"));
            let name = str_field(s, "name").unwrap_or_else(|| format!("Season {sn}"));
            (1..=max_s).contains(&sn).then(|| mk_season(sn, ec, name))
        })
        .collect();

    let mut episodes = Vec::new();
    for sn in 1..=max_s {
        if let Some((so, ep_arr)) = json
            .get(format!("season/{sn}"))
            .and_then(|so| Some((so, so.get("episodes")?.as_array()?)))
        {
            let mut ec = 0u32;
            for ep in ep_arr {
                let en = u32_field(ep, "episode_number");
                if en > 0 {
                    ec += 1;
                    let mut rec = EpisodeRecord::default();
                    (rec.show_id, rec.season_number, rec.episode_number) =
                        (show_id.to_string(), sn, en);
                    rec.name = str_field(ep, "name").unwrap_or_else(|| format!("Episode {en}"));
                    (rec.air_date, rec.overview) =
                        (str_field(ep, "air_date"), str_field(ep, "overview"));
                    episodes.push(rec);
                }
            }
            if !seasons.iter().any(|s| s.season_number == sn) {
                seasons.push(mk_season(
                    sn,
                    ec,
                    str_field(so, "name").unwrap_or_else(|| format!("Season {sn}")),
                ));
            }
        }
    }
    (seasons, episodes)
}

#[async_trait]
impl RichShowHydrator for TmdbRichHydrator {
    async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        self.fetch_unified_show_detail(show_id).await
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
}
