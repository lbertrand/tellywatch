use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::pure::availability::uk_today_from_epoch_secs;

/// Upcoming regional streaming release parsed from Movie of the Night Streaming Availability API v4 `/changes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamingUpcomingDrop {
    pub id: String,
    pub tmdb_id: Option<String>,
    pub imdb_id: Option<String>,
    pub show_title: String,
    pub release_year: Option<i64>,
    #[serde(default)]
    pub last_air_year: Option<i64>,
    #[serde(default)]
    pub timestamp: u64,
    pub season_number: u32,
    pub episode_number: u32,
    pub episode_title: String,
    pub air_date: String,
    pub provider_id: String,
    pub service_name: String,
    pub is_free_to_air: bool,
    pub deep_link: Option<String>,
}

/// Metadata recording the most recent Streaming Availability API sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamingAvailabilitySyncMetadata {
    pub region: String,
    pub last_synced_at: String,
    pub item_count: u64,
}

/// One parsed page of `/changes` from Movie of the Night v4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedChangesPage {
    pub drops: Vec<StreamingUpcomingDrop>,
    pub has_more: bool,
    pub next_cursor: Option<String>,
    pub min_timestamp: Option<u64>,
    pub max_timestamp: Option<u64>,
}

/// Defensive parser for Movie of the Night Streaming Availability API v4 `/changes` responses.
pub struct StreamingAvailabilityParser;

impl StreamingAvailabilityParser {
    /// Parses a `/changes` JSON payload into `ParsedChangesPage`.
    /// Malformed or irrelevant individual change objects are skipped rather than failing the page.
    pub fn parse_changes_page(json_str: &str) -> Result<ParsedChangesPage, String> {
        let root: Value = serde_json::from_str(json_str)
            .map_err(|e| format!("Failed to parse Streaming Availability JSON: {e}"))?;

        let has_more = root
            .get("hasMore")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let next_cursor = root
            .get("nextCursor")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let shows_map = root.get("shows").and_then(Value::as_object);
        let Some(changes) = root.get("changes").and_then(Value::as_array) else {
            return Ok(ParsedChangesPage {
                drops: Vec::new(),
                has_more,
                next_cursor,
                min_timestamp: None,
                max_timestamp: None,
            });
        };

        let mut drops = Vec::new();
        let mut seen_ids = HashSet::new();

        for change in changes {
            let Some(obj) = change.as_object() else {
                continue;
            };

            let change_type = obj
                .get("changeType")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if !change_type.eq_ignore_ascii_case("upcoming") {
                continue;
            }

            let show_type = obj
                .get("showType")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if !show_type.eq_ignore_ascii_case("series") {
                continue;
            }

            if let Some(opt_type) = obj
                .get("streamingOptionType")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if !matches!(
                    opt_type.to_ascii_lowercase().as_str(),
                    "subscription" | "sub" | "free" | "addon"
                ) {
                    continue;
                }
            }

            let Some(timestamp) = obj.get("timestamp").and_then(Value::as_u64) else {
                continue;
            };
            if timestamp == 0 {
                continue;
            }
            let air_date = uk_today_from_epoch_secs(timestamp);

            let Some(service_obj) = obj.get("service").and_then(Value::as_object) else {
                continue;
            };
            let Some(service_id) = service_obj
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let Some((provider_id, is_free_to_air)) = map_motn_service_to_uk_provider(service_id)
            else {
                continue;
            };
            let service_name = service_obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(service_id)
                .to_string();

            let Some(show_id) = obj
                .get("showId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };

            let Some(show_val) = shows_map.and_then(|m| m.get(show_id)) else {
                continue;
            };
            let Some(show_obj) = show_val.as_object() else {
                continue;
            };

            let show_title = show_obj
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(show_title) = show_title else {
                continue;
            };

            let tmdb_id = show_obj
                .get("tmdbId")
                .and_then(Value::as_str)
                .and_then(extract_tv_tmdb_id);
            let imdb_id = show_obj
                .get("imdbId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let release_year = show_obj
                .get("firstAirYear")
                .or_else(|| show_obj.get("releaseYear"))
                .and_then(Value::as_i64);
            let last_air_year = show_obj.get("lastAirYear").and_then(Value::as_i64);

            let item_type = obj
                .get("itemType")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("show")
                .to_ascii_lowercase();
            let raw_season = obj
                .get("season")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            let raw_episode = obj
                .get("episode")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());

            let (season_number, episode_number, episode_title) = match item_type.as_str() {
                "episode" => {
                    let s = raw_season.unwrap_or(1).max(1);
                    let e = raw_episode.unwrap_or(1).max(1);
                    (s, e, format!("S{s:02}E{e:02}"))
                }
                "season" => {
                    let s = raw_season.unwrap_or(1).max(1);
                    (s, 1, format!("Season {s} Premiere"))
                }
                _ => (1, 1, "Series Premiere".to_string()),
            };

            let deep_link = obj
                .get("link")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);

            let id_key = tmdb_id.as_deref().unwrap_or(show_id);
            let id = format!(
                "motn:{id_key}:s{season_number}:e{episode_number}:{provider_id}:{air_date}"
            );
            if !seen_ids.insert(id.clone()) {
                continue;
            }

            drops.push(StreamingUpcomingDrop {
                id,
                tmdb_id,
                imdb_id,
                show_title: show_title.to_string(),
                release_year,
                last_air_year,
                timestamp,
                season_number,
                episode_number,
                episode_title,
                air_date,
                provider_id: provider_id.to_string(),
                service_name,
                is_free_to_air,
                deep_link,
            });
        }

        let min_timestamp = drops.iter().map(|d| d.timestamp).min();
        let max_timestamp = drops.iter().map(|d| d.timestamp).max();

        Ok(ParsedChangesPage {
            drops,
            has_more,
            next_cursor,
            min_timestamp,
            max_timestamp,
        })
    }
}

/// Returns `true` when a drop clearly belongs to an older back-catalogue series rather than a
/// current or ongoing release. Ongoing multi-season shows without `lastAirYear` are preserved.
pub fn is_back_catalogue_drop(drop: &StreamingUpcomingDrop, current_year: i64) -> bool {
    if let Some(last_year) = drop.last_air_year {
        return last_year < current_year - 2;
    }
    if drop.season_number <= 1 {
        return drop.release_year.is_some_and(|y| y < current_year - 2);
    }
    false
}

/// Extracts numeric TV TMDB ID from Movie of the Night's `tmdbId` (e.g. `"tv/226637"` -> `Some("226637")`).
/// Rejects `"movie/..."` values.
pub fn extract_tv_tmdb_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("tv/") {
        let digits = rest.trim();
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return Some(digits.to_string());
        }
        return None;
    }
    if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Some(trimmed.to_string());
    }
    None
}

/// Maps a Movie of the Night `service.id` to `(canonical_provider_id, is_free_to_air)`.
pub fn map_motn_service_to_uk_provider(service_id: &str) -> Option<(&'static str, bool)> {
    match service_id.trim().to_ascii_lowercase().as_str() {
        "disney" => Some(("disney_plus_uk", false)),
        "netflix" => Some(("netflix_uk", false)),
        "prime" => Some(("prime_video_uk", false)),
        "apple" => Some(("apple_tv_plus", false)),
        "paramount" => Some(("paramount_plus", false)),
        "now" => Some(("now_tv", false)),
        "sky" => Some(("sky_tv", false)),
        "iplayer" | "bbc" => Some(("bbc_iplayer", true)),
        "itvx" | "itv" => Some(("itvx", true)),
        "all4" | "channel4" => Some(("channel4", true)),
        "channel5" | "my5" => Some(("channel5", true)),
        "discovery" => Some(("discovery_plus", false)),
        "max" | "hbo" => Some(("hbo_max", false)),
        "mgm" => Some(("mgm_plus", false)),
        "uktv" | "u" => Some(("uktv_play", true)),
        _ => None,
    }
}

/// Maps enabled TellyWatch provider IDs to Movie of the Night UK catalog identifiers.
/// Falls back to the full UK catalog set when none match or the input is empty.
pub fn uk_catalogs_for_enabled_providers(enabled_providers: &[String]) -> Vec<&'static str> {
    let mut catalogs = Vec::new();
    let mut push = |c: &'static str| {
        if !catalogs.contains(&c) {
            catalogs.push(c);
        }
    };

    for p in enabled_providers {
        match p.trim().to_ascii_lowercase().as_str() {
            "disney_plus_uk" | "disney_plus" => push("disney"),
            "netflix_uk" | "netflix" => push("netflix"),
            "prime_video_uk" | "prime_video" => push("prime"),
            "apple_tv_plus" | "apple_tv" => push("apple"),
            "paramount_plus" | "paramount" => push("paramount"),
            "now_tv" | "now" | "sky_tv" | "sky" => push("now"),
            "bbc_iplayer" => push("iplayer"),
            "itvx" => push("itvx"),
            "channel4" => push("all4"),
            "channel5" => push("channel5"),
            "discovery_plus" => push("discovery"),
            "hbo_max" | "max" => push("hbo"),
            "mgm_plus" | "mgm" => push("mgm"),
            _ => {}
        }
    }

    if catalogs.is_empty() {
        vec![
            "disney",
            "netflix",
            "prime",
            "apple",
            "paramount",
            "now",
            "iplayer",
            "itvx",
            "all4",
            "channel5",
            "discovery",
            "hbo",
        ]
    } else {
        catalogs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_upcoming_series_changes_and_skips_movies_rentals_and_malformed() {
        let json = r#"{
            "changes": [
                {
                    "changeType": "upcoming",
                    "itemType": "season",
                    "showId": "hp-1",
                    "showType": "series",
                    "season": 3,
                    "episode": null,
                    "service": { "id": "disney", "name": "Disney+" },
                    "streamingOptionType": "subscription",
                    "timestamp": 1799236800,
                    "link": "https://www.disneyplus.com/series/high-potential"
                },
                {
                    "changeType": "upcoming",
                    "itemType": "episode",
                    "showId": "dig-1",
                    "showType": "series",
                    "season": 1,
                    "episode": 1,
                    "service": { "id": "now", "name": "NOW" },
                    "streamingOptionType": "sub",
                    "timestamp": 1798977600
                },
                {
                    "changeType": "upcoming",
                    "itemType": "show",
                    "showId": "mov-1",
                    "showType": "movie",
                    "service": { "id": "netflix", "name": "Netflix" },
                    "streamingOptionType": "sub",
                    "timestamp": 1798977600
                },
                {
                    "changeType": "upcoming",
                    "itemType": "season",
                    "showId": "hp-1",
                    "showType": "series",
                    "season": 3,
                    "service": { "id": "prime", "name": "Prime Video" },
                    "streamingOptionType": "buy",
                    "timestamp": 1799236800
                },
                {
                    "changeType": "upcoming",
                    "itemType": "season",
                    "showId": "broken-no-show",
                    "showType": "series",
                    "season": 1,
                    "service": { "id": "disney", "name": "Disney+" },
                    "timestamp": 1799236800
                },
                "malformed-entry"
            ],
            "shows": {
                "hp-1": {
                    "id": "hp-1",
                    "tmdbId": "tv/226637",
                    "imdbId": "tt22091076",
                    "title": "High Potential",
                    "firstAirYear": 2024
                },
                "dig-1": {
                    "id": "dig-1",
                    "tmdbId": "tv/290826",
                    "imdbId": "tt30000001",
                    "title": "DIG",
                    "firstAirYear": 2026
                },
                "mov-1": {
                    "id": "mov-1",
                    "tmdbId": "movie/999",
                    "title": "Some Movie"
                }
            },
            "hasMore": true,
            "nextCursor": "cursor-2"
        }"#;

        let page = StreamingAvailabilityParser::parse_changes_page(json).unwrap();
        assert!(page.has_more);
        assert_eq!(page.next_cursor.as_deref(), Some("cursor-2"));
        assert_eq!(page.drops.len(), 2);

        let hp = &page.drops[0];
        assert_eq!(hp.tmdb_id.as_deref(), Some("226637"));
        assert_eq!(hp.imdb_id.as_deref(), Some("tt22091076"));
        assert_eq!(hp.show_title, "High Potential");
        assert_eq!(hp.season_number, 3);
        assert_eq!(hp.episode_number, 1);
        assert_eq!(hp.episode_title, "Season 3 Premiere");
        assert_eq!(hp.air_date, "2027-01-06");
        assert_eq!(hp.provider_id, "disney_plus_uk");
        assert_eq!(hp.id, "motn:226637:s3:e1:disney_plus_uk:2027-01-06");

        let dig = &page.drops[1];
        assert_eq!(dig.tmdb_id.as_deref(), Some("290826"));
        assert_eq!(dig.air_date, "2027-01-03");
        assert_eq!(dig.provider_id, "now_tv");
        assert_eq!(dig.episode_title, "S01E01");
    }

    #[test]
    fn maps_uk_catalogs_from_enabled_providers() {
        let catalogs = uk_catalogs_for_enabled_providers(&[
            "disney_plus_uk".into(),
            "sky_tv".into(),
            "now_tv".into(),
        ]);
        assert_eq!(catalogs, vec!["disney", "now"]);

        let fallback = uk_catalogs_for_enabled_providers(&[]);
        assert!(fallback.contains(&"disney"));
        assert!(fallback.contains(&"netflix"));
    }

    #[test]
    fn parses_last_air_year_timestamps_and_detects_back_catalogue() {
        let json = r#"{
            "changes": [
                {
                    "changeType": "upcoming",
                    "itemType": "episode",
                    "showId": "peep",
                    "showType": "series",
                    "season": 9,
                    "episode": 6,
                    "service": { "id": "now", "name": "NOW" },
                    "streamingOptionType": "subscription",
                    "timestamp": 1798416000
                },
                {
                    "changeType": "upcoming",
                    "itemType": "episode",
                    "showId": "murdoch",
                    "showType": "series",
                    "season": 20,
                    "episode": 1,
                    "service": { "id": "now", "name": "NOW" },
                    "streamingOptionType": "subscription",
                    "timestamp": 1798977600
                },
                {
                    "changeType": "upcoming",
                    "itemType": "season",
                    "showId": "unforgotten",
                    "showType": "series",
                    "season": 7,
                    "service": { "id": "itvx", "name": "ITVX" },
                    "streamingOptionType": "free",
                    "timestamp": 1798977600
                }
            ],
            "shows": {
                "peep": { "id": "peep", "tmdbId": "tv/815", "title": "Peep Show", "firstAirYear": 2003, "lastAirYear": 2015 },
                "murdoch": { "id": "murdoch", "tmdbId": "tv/12786", "title": "Murdoch Mysteries", "firstAirYear": 2008, "lastAirYear": 2026 },
                "unforgotten": { "id": "unforgotten", "tmdbId": "tv/62505", "title": "Unforgotten", "firstAirYear": 2015 }
            },
            "hasMore": false
        }"#;

        let page = StreamingAvailabilityParser::parse_changes_page(json).unwrap();
        assert_eq!(page.min_timestamp, Some(1798416000));
        assert_eq!(page.max_timestamp, Some(1798977600));
        assert_eq!(page.drops.len(), 3);

        let peep = &page.drops[0];
        assert_eq!(peep.last_air_year, Some(2015));
        assert_eq!(peep.timestamp, 1798416000);
        assert!(is_back_catalogue_drop(peep, 2026));

        let murdoch = &page.drops[1];
        assert_eq!(murdoch.last_air_year, Some(2026));
        assert!(!is_back_catalogue_drop(murdoch, 2026));

        let unforgotten = &page.drops[2];
        assert_eq!(unforgotten.last_air_year, None);
        assert!(!is_back_catalogue_drop(unforgotten, 2026));
    }
}
