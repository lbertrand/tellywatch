use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use shared::models::{is_uk_ott_sky_provider, EngineError, ProviderDeepLink};

use crate::pure::daily_export::format_rfc3339;
use crate::pure::ProviderNormalizer;
use crate::shell::tmdb_adapter::map_tmdb_id_to_provider;
use crate::tmdb::client::TmdbClient;
use crate::tmdb::details::TmdbRichHydrator;
use crate::tmdb::details_parser::{str_field, u32_field};
use crate::traits::WatchProviderCacheStore;

pub const WATCH_PROVIDERS_CACHE_TTL_SECS: u64 = 86_400; // 24 hours

/// Parsed regional watch-provider result from TMDB `/3/tv/{id}/watch/providers`
/// or `/3/tv/{id}/season/{season_number}/watch/providers`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowWatchProvidersResult {
    pub region: String,
    pub provider_ids: Vec<String>,
    pub provider_links: Vec<ProviderDeepLink>,
    pub raw_provider_names: Vec<String>,
    pub has_now_or_sky: bool,
}

/// Parses TMDB `watch/providers` JSON for `region` (e.g. `"GB"`), inspecting `flatrate`, `ads`, and `free`.
pub fn parse_region_watch_providers(
    json: &serde_json::Value,
    show_id: &str,
    region: &str,
) -> ShowWatchProvidersResult {
    let region_upper = region.trim().to_uppercase();
    let wp = json
        .get("watch/providers")
        .or_else(|| json.get("watch_providers"));
    let Some(region_obj) = wp
        .and_then(|w| w.get("results"))
        .or_else(|| json.get("results"))
        .and_then(|r| {
            r.get(&region_upper).or_else(|| {
                if region_upper == "UK" {
                    r.get("GB")
                } else {
                    None
                }
            })
        })
    else {
        return ShowWatchProvidersResult {
            region: region_upper,
            ..Default::default()
        };
    };

    let default_link = str_field(region_obj, "link").unwrap_or_else(|| {
        format!("https://www.themoviedb.org/tv/{show_id}/watch?locale={region_upper}")
    });

    let mut seen = HashSet::new();
    let mut provider_ids = Vec::new();
    let mut provider_links = Vec::new();
    let mut raw_provider_names = Vec::new();

    for entry in ["flatrate", "ads", "free"]
        .into_iter()
        .filter_map(|bucket| region_obj.get(bucket)?.as_array())
        .flatten()
    {
        let raw_opt = str_field(entry, "provider_name").or_else(|| {
            map_tmdb_id_to_provider(u32_field(entry, "provider_id")).map(|(_, n, _)| n.to_string())
        });
        let Some(raw_name) = raw_opt else {
            continue;
        };
        if !raw_provider_names.iter().any(|n| n == &raw_name) {
            raw_provider_names.push(raw_name.clone());
        }
        if let Some(canon) = ProviderNormalizer::normalize(&raw_name) {
            if seen.insert(canon.slug.clone()) {
                let url = str_field(entry, "url")
                    .or_else(|| str_field(entry, "link"))
                    .unwrap_or_else(|| default_link.clone());
                provider_ids.push(canon.slug.clone());
                provider_links.push(ProviderDeepLink {
                    provider_id: canon.slug,
                    provider_name: canon.name,
                    icon_slug: canon.icon_slug,
                    url,
                });
            }
        }
    }

    let has_now_or_sky = provider_ids.iter().any(|p| is_uk_ott_sky_provider(p))
        || raw_provider_names.iter().any(|name| {
            let lower = name.to_ascii_lowercase();
            lower == "now"
                || lower.starts_with("now ")
                || lower.contains("sky go")
                || lower == "sky"
                || lower.starts_with("sky ")
        });

    ShowWatchProvidersResult {
        region: region_upper,
        provider_ids,
        provider_links,
        raw_provider_names,
        has_now_or_sky,
    }
}

impl TmdbRichHydrator {
    async fn fetch_watch_providers_url(
        &self,
        url: &str,
        show_id: &str,
        region: &str,
    ) -> Result<ShowWatchProvidersResult, EngineError> {
        let key_opt = self.resolve_api_key().await;
        let mut req = self
            .client
            .get(url)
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
            EngineError::ConnectionFailed(format!(
                "TMDB watch providers request failed: {}",
                redact(e)
            ))
        })?;

        let st = resp.status();
        if st == reqwest::StatusCode::NOT_FOUND {
            return Ok(ShowWatchProvidersResult {
                region: region.trim().to_uppercase(),
                ..Default::default()
            });
        }
        if !st.is_success() {
            return Err(EngineError::ConnectionFailed(format!(
                "TMDB watch providers failed (HTTP {}: {st})",
                st.as_u16()
            )));
        }

        let json: serde_json::Value = resp.json().await.map_err(|e| {
            EngineError::ConnectionFailed(format!(
                "Failed to parse TMDB watch providers JSON: {}",
                redact(e)
            ))
        })?;

        Ok(parse_region_watch_providers(&json, show_id, region))
    }

    /// Queries `GET /3/tv/{series_id}/watch/providers` and extracts `results.{region}`.
    pub async fn fetch_tv_watch_providers(
        &self,
        show_id: &str,
        region: &str,
    ) -> Result<ShowWatchProvidersResult, EngineError> {
        let id = show_id.trim();
        if id.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "show_id must not be empty".into(),
            ));
        }
        let base = self.base_url.trim_end_matches('/');
        let pfx = if base.ends_with("/3") { "" } else { "/3" };
        let url = format!("{base}{pfx}/tv/{id}/watch/providers");
        self.fetch_watch_providers_url(&url, id, region).await
    }

    /// Queries `GET /3/tv/{series_id}/season/{season_number}/watch/providers` and extracts `results.{region}`.
    pub async fn fetch_season_watch_providers(
        &self,
        show_id: &str,
        season_number: u32,
        region: &str,
    ) -> Result<ShowWatchProvidersResult, EngineError> {
        let id = show_id.trim();
        if id.is_empty() {
            return Err(EngineError::ConnectionFailed(
                "show_id must not be empty".into(),
            ));
        }
        let base = self.base_url.trim_end_matches('/');
        let pfx = if base.ends_with("/3") { "" } else { "/3" };
        let url = format!("{base}{pfx}/tv/{id}/season/{season_number}/watch/providers");
        self.fetch_watch_providers_url(&url, id, region).await
    }

    /// Fetches regional watch providers with a 24-hour SQLite cache backed by `WatchProviderCacheStore`.
    pub async fn fetch_tv_watch_providers_cached(
        &self,
        show_id: &str,
        season_number: Option<u32>,
        region: &str,
        cache: &dyn WatchProviderCacheStore,
    ) -> Result<ShowWatchProvidersResult, EngineError> {
        let region_upper = region.trim().to_uppercase();
        let season_key = season_number.map(|s| s as i32).unwrap_or(-1);

        if let Some((provider_ids, raw_provider_names)) = cache
            .get_fresh_watch_provider_cache(
                show_id,
                season_key,
                &region_upper,
                WATCH_PROVIDERS_CACHE_TTL_SECS,
            )
            .await?
        {
            let has_now_or_sky = provider_ids.iter().any(|p| is_uk_ott_sky_provider(p))
                || raw_provider_names.iter().any(|name| {
                    let lower = name.to_ascii_lowercase();
                    lower == "now"
                        || lower.starts_with("now ")
                        || lower.contains("sky go")
                        || lower == "sky"
                        || lower.starts_with("sky ")
                });
            return Ok(ShowWatchProvidersResult {
                region: region_upper,
                provider_ids,
                provider_links: Vec::new(),
                raw_provider_names,
                has_now_or_sky,
            });
        }

        let res = match season_number {
            Some(sn) => {
                self.fetch_season_watch_providers(show_id, sn, &region_upper)
                    .await?
            }
            None => {
                self.fetch_tv_watch_providers(show_id, &region_upper)
                    .await?
            }
        };

        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let fetched_at = format_rfc3339(now_secs);
        let _ = cache
            .upsert_watch_provider_cache(
                show_id,
                season_key,
                &region_upper,
                &res.provider_ids,
                &res.raw_provider_names,
                &fetched_at,
            )
            .await;

        Ok(res)
    }
}

impl TmdbClient {
    /// Queries `GET /3/tv/{series_id}/watch/providers` for `region`.
    pub async fn fetch_tv_watch_providers(
        &self,
        show_id: &str,
        region: &str,
    ) -> Result<ShowWatchProvidersResult, EngineError> {
        self.rich_hydrator()
            .fetch_tv_watch_providers(show_id, region)
            .await
    }

    /// Queries `GET /3/tv/{series_id}/season/{season_number}/watch/providers` for `region`.
    pub async fn fetch_season_watch_providers(
        &self,
        show_id: &str,
        season_number: u32,
        region: &str,
    ) -> Result<ShowWatchProvidersResult, EngineError> {
        self.rich_hydrator()
            .fetch_season_watch_providers(show_id, season_number, region)
            .await
    }

    /// Queries regional watch providers with a 24-hour cache.
    pub async fn fetch_tv_watch_providers_cached(
        &self,
        show_id: &str,
        season_number: Option<u32>,
        region: &str,
        cache: &dyn WatchProviderCacheStore,
    ) -> Result<ShowWatchProvidersResult, EngineError> {
        self.rich_hydrator()
            .fetch_tv_watch_providers_cached(show_id, season_number, region, cache)
            .await
    }
}
