use crate::pure::{parse_bbfc_rating, ProviderNormalizer};
use crate::shell::tmdb_adapter::map_tmdb_id_to_provider;
use crate::tmdb::client::{TmdbClient, DEFAULT_TIMEOUT_SECS, DEFAULT_TMDB_BASE_URL};
use crate::traits::{ConfigStore, RichShowHydrator};
use async_trait::async_trait;
use shared::models::{
    EngineError, EpisodeRecord, NextEpisodeAirInfo, ProviderDeepLink, RichShowDetail,
    SeasonSummary, TrailerMetadata,
};
use std::collections::HashSet;
use std::ops::Deref;
use std::sync::Arc;
use std::time::Duration;

/// Maximum number of seasons appended in a single TMDB `append_to_response` call.
pub const MAX_APPENDED_SEASONS: usize = 15;

/// Default TMDB poster image base URL.
pub const DEFAULT_TMDB_POSTER_BASE_URL: &str = "https://image.tmdb.org/t/p/w500";

/// Default TMDB backdrop image base URL.
pub const DEFAULT_TMDB_BACKDROP_BASE_URL: &str = "https://image.tmdb.org/t/p/w1280";

/// Hydrated show payload combining rich show detail, season summaries, and episode records.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HydratedShowPayload {
    pub detail: RichShowDetail,
    pub seasons: Vec<SeasonSummary>,
    pub episodes: Vec<EpisodeRecord>,
}

impl HydratedShowPayload {
    /// Returns true if at least one episode was hydrated for this show.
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

/// Outcome of a single-request TMDB rich show hydration call.
#[derive(Debug, Clone, PartialEq)]
pub enum RichHydrationOutcome {
    /// Show metadata, UK providers, trailer, BBFC rating, and up to 15 seasons hydrated.
    Hydrated(HydratedShowPayload),
    /// Show returned terminal 404 Not Found and should not be retried.
    Unavailable,
}

impl RichHydrationOutcome {
    /// Returns true if the show was marked unavailable (terminal 404).
    pub fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }

    /// Returns true if the show was hydrated with rich detail.
    pub fn is_hydrated(&self) -> bool {
        matches!(self, Self::Hydrated(_))
    }

    /// Returns a reference to the hydrated `RichShowDetail` if available.
    pub fn detail(&self) -> Option<&RichShowDetail> {
        match self {
            Self::Hydrated(payload) => Some(&payload.detail),
            Self::Unavailable => None,
        }
    }

    /// Consumes the outcome and returns the `RichShowDetail` if available.
    pub fn into_detail(self) -> Option<RichShowDetail> {
        match self {
            Self::Hydrated(payload) => Some(payload.detail),
            Self::Unavailable => None,
        }
    }
}

/// Unified 1-call TMDB show hydrator executing `GET /3/tv/{id}?append_to_response=...`.
#[derive(Clone)]
pub struct TmdbRichHydrator {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) poster_base_url: String,
    pub(crate) backdrop_base_url: String,
    pub(crate) api_key: Option<String>,
    pub(crate) config_store: Option<Arc<dyn ConfigStore>>,
    pub(crate) max_seasons: usize,
}

impl std::fmt::Debug for TmdbRichHydrator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TmdbRichHydrator")
            .field("base_url", &self.base_url)
            .field("has_api_key", &self.api_key.is_some())
            .field("has_config_store", &self.config_store.is_some())
            .field("max_seasons", &self.max_seasons)
            .finish()
    }
}

impl Default for TmdbRichHydrator {
    fn default() -> Self {
        Self::new()
    }
}

impl From<TmdbClient> for TmdbRichHydrator {
    fn from(tmdb_client: TmdbClient) -> Self {
        Self::from_tmdb_client(&tmdb_client)
    }
}

impl TmdbRichHydrator {
    /// Creates a new `TmdbRichHydrator` with default endpoints and 15-season clamp.
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .unwrap_or_default();

        Self {
            client,
            base_url: DEFAULT_TMDB_BASE_URL.to_string(),
            poster_base_url: DEFAULT_TMDB_POSTER_BASE_URL.to_string(),
            backdrop_base_url: DEFAULT_TMDB_BACKDROP_BASE_URL.to_string(),
            api_key: None,
            config_store: None,
            max_seasons: MAX_APPENDED_SEASONS,
        }
    }

    /// Creates a `TmdbRichHydrator` sharing configuration from a `TmdbClient`.
    pub fn from_tmdb_client(tmdb_client: &TmdbClient) -> Self {
        Self {
            client: tmdb_client.client.clone(),
            base_url: tmdb_client.base_url.clone(),
            poster_base_url: DEFAULT_TMDB_POSTER_BASE_URL.to_string(),
            backdrop_base_url: DEFAULT_TMDB_BACKDROP_BASE_URL.to_string(),
            api_key: tmdb_client.api_key.clone(),
            config_store: None,
            max_seasons: MAX_APPENDED_SEASONS,
        }
    }

    /// Sets a custom TMDB API base URL.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Returns the configured base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Sets the requested number of seasons to append, clamped to `MAX_APPENDED_SEASONS` (15).
    pub fn with_season_count(mut self, seasons: usize) -> Self {
        self.max_seasons = seasons.min(MAX_APPENDED_SEASONS);
        self
    }

    /// Returns the clamped number of seasons to append per request.
    pub fn max_seasons(&self) -> usize {
        self.max_seasons
    }

    /// Builds the `append_to_response` query value clamping appended seasons to at most 15.
    pub fn build_append_to_response(season_count: usize) -> String {
        let clamped = season_count.min(MAX_APPENDED_SEASONS);
        let mut parts = vec![
            "external_ids".to_string(),
            "content_ratings".to_string(),
            "videos".to_string(),
            "watch/providers".to_string(),
        ];
        for n in 1..=clamped {
            parts.push(format!("season/{n}"));
        }
        parts.join(",")
    }

    fn endpoint_url(&self, show_id: &str) -> String {
        let trimmed = self.base_url.trim_end_matches('/');
        if trimmed.ends_with("/3") {
            format!("{trimmed}/tv/{show_id}")
        } else {
            format!("{trimmed}/3/tv/{show_id}")
        }
    }

    /// Executes single-request hydration for `show_id` using `append_to_response`.
    pub async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<RichHydrationOutcome, EngineError> {
        self.fetch_unified_show_detail_for_seasons(show_id, self.max_seasons)
            .await
    }

    /// Executes single-request hydration for `show_id` with `season_count` clamped to 15.
    pub async fn fetch_unified_show_detail_for_seasons(
        &self,
        show_id: &str,
        season_count: usize,
    ) -> Result<RichHydrationOutcome, EngineError> {
        let trimmed_id = show_id.trim();
        let url = self.endpoint_url(trimmed_id);
        let append_value = Self::build_append_to_response(season_count);

        let resp = self
            .client
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/json")
            .query(&[("append_to_response", append_value.as_str())])
            .send()
            .await
            .map_err(|e| EngineError::ConnectionFailed(e.to_string()))?;

        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(RichHydrationOutcome::Unavailable);
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| EngineError::ConnectionFailed(e.to_string()))?;

        let clamped_limit = season_count.min(MAX_APPENDED_SEASONS);
        let payload = parse_unified_payload(
            &json,
            trimmed_id,
            &self.poster_base_url,
            &self.backdrop_base_url,
            clamped_limit,
        );
        Ok(RichHydrationOutcome::Hydrated(payload))
    }
}

fn parse_unified_payload(
    json: &serde_json::Value,
    fallback_id: &str,
    poster_base_url: &str,
    backdrop_base_url: &str,
    clamped_seasons: usize,
) -> HydratedShowPayload {
    let id = json
        .get("id")
        .and_then(|v| match v {
            serde_json::Value::Number(n) => Some(n.to_string()),
            serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        })
        .unwrap_or_else(|| fallback_id.to_string());

    let title = json
        .get("name")
        .or_else(|| json.get("original_name"))
        .or_else(|| json.get("title"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&id)
        .to_string();

    let release_year = json
        .get("first_air_date")
        .and_then(|v| v.as_str())
        .and_then(|d| {
            let trimmed = d.trim();
            if trimmed.len() >= 4 {
                trimmed[..4].parse::<u32>().ok()
            } else {
                None
            }
        });

    let overview = non_empty_str(json.get("overview"));
    let poster_url = format_media_url(json.get("poster_path"), poster_base_url);
    let backdrop_url = format_media_url(json.get("backdrop_path"), backdrop_base_url);
    let tagline = non_empty_str(json.get("tagline"));
    let status = non_empty_str(json.get("status"));
    let bbfc_rating = parse_bbfc_rating(json);
    let genres = parse_genres(json);
    let episode_run_time = parse_episode_run_time(json);
    let vote_average = json.get("vote_average").and_then(|v| v.as_f64());
    let popularity = json.get("popularity").and_then(|v| v.as_f64());
    let (provider_ids, provider_links) = parse_gb_watch_providers(json, &id);
    let trailer = parse_youtube_trailer(json);
    let next_episode_to_air = parse_next_episode_to_air(json);
    let (imdb_id, tvdb_id) = parse_external_ids(json);
    let (seasons, episodes) = parse_seasons_and_episodes(json, &id, clamped_seasons);

    let detail = RichShowDetail {
        id,
        title,
        release_year,
        overview,
        poster_url,
        backdrop_url,
        tagline,
        status,
        bbfc_rating,
        genres,
        episode_run_time,
        vote_average,
        popularity,
        provider_ids,
        provider_links,
        trailer,
        next_episode_to_air,
        imdb_id,
        tvdb_id,
    };

    HydratedShowPayload {
        detail,
        seasons,
        episodes,
    }
}

fn non_empty_str(val: Option<&serde_json::Value>) -> Option<String> {
    val.and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "none" && *s != "null")
        .map(str::to_string)
}

fn format_media_url(val: Option<&serde_json::Value>, base_url: &str) -> Option<String> {
    let raw = non_empty_str(val)?;
    if raw.starts_with("http://") || raw.starts_with("https://") {
        Some(raw)
    } else {
        Some(format!(
            "{}/{}",
            base_url.trim_end_matches('/'),
            raw.trim_start_matches('/')
        ))
    }
}

fn parse_genres(json: &serde_json::Value) -> Vec<String> {
    let Some(arr) = json.get("genres").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            item.get("name")
                .and_then(|v| v.as_str())
                .or_else(|| item.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .collect()
}

fn parse_episode_run_time(json: &serde_json::Value) -> Option<u32> {
    let rt = json.get("episode_run_time")?;
    if let Some(arr) = rt.as_array() {
        arr.iter()
            .filter_map(|v| v.as_u64())
            .find(|&n| n > 0)
            .map(|n| n as u32)
    } else {
        rt.as_u64().filter(|&n| n > 0).map(|n| n as u32)
    }
}

fn parse_gb_watch_providers(
    json: &serde_json::Value,
    show_id: &str,
) -> (Vec<String>, Vec<ProviderDeepLink>) {
    let gb_obj = json
        .get("watch/providers")
        .and_then(|wp| wp.get("results"))
        .and_then(|r| r.get("GB"))
        .or_else(|| {
            json.get("watch_providers")
                .and_then(|wp| wp.get("results"))
                .and_then(|r| r.get("GB"))
        })
        .or_else(|| json.get("results").and_then(|r| r.get("GB")));

    let Some(gb) = gb_obj else {
        return (Vec::new(), Vec::new());
    };

    let default_link = non_empty_str(gb.get("link"))
        .unwrap_or_else(|| format!("https://www.themoviedb.org/tv/{show_id}/watch?locale=GB"));

    let mut seen_slugs = HashSet::new();
    let mut provider_ids = Vec::new();
    let mut provider_links = Vec::new();

    for bucket in ["flatrate", "free", "ads"] {
        let Some(entries) = gb.get(bucket).and_then(|v| v.as_array()) else {
            continue;
        };
        for entry in entries {
            let raw_name = non_empty_str(entry.get("provider_name")).or_else(|| {
                entry
                    .get("provider_id")
                    .and_then(|v| v.as_u64())
                    .and_then(|id| map_tmdb_id_to_provider(id as u32))
                    .map(|(_, name, _)| name.to_string())
            });
            let Some(name) = raw_name else {
                continue;
            };
            let Some(canonical) = ProviderNormalizer::normalize(&name) else {
                continue;
            };
            if seen_slugs.insert(canonical.slug.clone()) {
                let url = non_empty_str(entry.get("url").or_else(|| entry.get("link")))
                    .unwrap_or_else(|| default_link.clone());
                provider_ids.push(canonical.slug.clone());
                provider_links.push(ProviderDeepLink {
                    provider_id: canonical.slug,
                    provider_name: canonical.name,
                    icon_slug: canonical.icon_slug,
                    url,
                });
            }
        }
    }

    (provider_ids, provider_links)
}

fn parse_youtube_trailer(json: &serde_json::Value) -> Option<TrailerMetadata> {
    let results = json
        .get("videos")
        .and_then(|v| v.get("results"))
        .and_then(|r| r.as_array())?;

    let mut best: Option<(u8, TrailerMetadata)> = None;

    for item in results {
        let site = item
            .get("site")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if !site.eq_ignore_ascii_case("YouTube") {
            continue;
        }
        let Some(key) = non_empty_str(item.get("key")) else {
            continue;
        };
        let video_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let official = item
            .get("official")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let name = non_empty_str(item.get("name")).unwrap_or_else(|| "Trailer".to_string());

        let rank = match (
            video_type.eq_ignore_ascii_case("Trailer"),
            video_type.eq_ignore_ascii_case("Teaser"),
            official,
        ) {
            (true, _, true) => 4,
            (true, _, false) => 3,
            (_, true, true) => 2,
            (_, true, false) => 1,
            _ => 0,
        };

        let candidate = TrailerMetadata {
            key,
            site: "YouTube".to_string(),
            name,
            official,
        };

        if best.as_ref().is_none_or(|(best_rank, _)| rank > *best_rank) {
            best = Some((rank, candidate));
        }
    }

    best.map(|(_, trailer)| trailer)
}

fn parse_next_episode_to_air(json: &serde_json::Value) -> Option<NextEpisodeAirInfo> {
    let obj = json.get("next_episode_to_air")?.as_object()?;
    let season_number = obj.get("season_number")?.as_u64()? as u32;
    let episode_number = obj.get("episode_number")?.as_u64()? as u32;
    let air_date = non_empty_str(obj.get("air_date"))?;
    let name =
        non_empty_str(obj.get("name")).unwrap_or_else(|| format!("Episode {episode_number}"));

    Some(NextEpisodeAirInfo {
        season_number,
        episode_number,
        name,
        air_date,
    })
}

fn parse_external_ids(json: &serde_json::Value) -> (Option<String>, Option<String>) {
    let Some(ext) = json.get("external_ids") else {
        return (None, None);
    };
    let imdb_id = non_empty_str(ext.get("imdb_id"));
    let tvdb_id = ext.get("tvdb_id").and_then(|v| {
        if let Some(n) = v.as_i64() {
            if n > 0 {
                Some(n.to_string())
            } else {
                None
            }
        } else {
            non_empty_str(Some(v))
        }
    });
    (imdb_id, tvdb_id)
}

fn parse_seasons_and_episodes(
    json: &serde_json::Value,
    show_id: &str,
    clamped_seasons: usize,
) -> (Vec<SeasonSummary>, Vec<EpisodeRecord>) {
    let max_season_num = clamped_seasons.min(MAX_APPENDED_SEASONS) as u32;
    let mut seasons = Vec::new();

    if let Some(seasons_arr) = json.get("seasons").and_then(|v| v.as_array()) {
        for s in seasons_arr {
            let season_number = s.get("season_number").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            if season_number == 0 || season_number > max_season_num {
                continue;
            }
            let episode_count = s.get("episode_count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let name = s
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Season {season_number}"));

            seasons.push(SeasonSummary {
                season_number,
                episode_count,
                name,
            });
        }
    }

    let mut episodes = Vec::new();
    for season_num in 1..=max_season_num {
        let key = format!("season/{season_num}");
        let Some(season_obj) = json.get(&key) else {
            continue;
        };
        let Some(ep_arr) = season_obj.get("episodes").and_then(|v| v.as_array()) else {
            continue;
        };
        let mut season_ep_count = 0u32;
        for ep in ep_arr {
            let episode_number = ep
                .get("episode_number")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            if episode_number == 0 {
                continue;
            }
            season_ep_count += 1;
            let name = ep
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Episode {episode_number}"));
            let air_date = ep
                .get("air_date")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string);
            let overview = ep
                .get("overview")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|o| !o.is_empty())
                .map(str::to_string);

            episodes.push(EpisodeRecord {
                show_id: show_id.to_string(),
                season_number: season_num,
                episode_number,
                name,
                air_date,
                overview,
            });
        }
        if !seasons.iter().any(|s| s.season_number == season_num) {
            let name = non_empty_str(season_obj.get("name"))
                .unwrap_or_else(|| format!("Season {season_num}"));
            seasons.push(SeasonSummary {
                season_number: season_num,
                episode_count: season_ep_count,
                name,
            });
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
        TmdbRichHydrator::fetch_unified_show_detail(self, show_id).await
    }
}
