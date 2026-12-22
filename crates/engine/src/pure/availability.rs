use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use shared::models::{
    canonical_display_priority, canonical_provider_display_name, format_uk_streaming_label,
    infer_uk_provider_from_network, is_global_svod_network, is_uk_domestic_network,
    is_uk_ott_sky_provider, matches_sky_linear_subscription, matches_subscription,
    AvailabilityBadge, DateSource, EpisodeAvailability, NextEpisodeAirInfo, RegionalDate,
    ShowAvailability, ShowProgress, UpNextEpisode, WatchCategory,
};

/// Minimal regular-episode metadata needed to resolve regional UK availability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpisodeFact {
    pub season_number: u32,
    pub episode_number: u32,
    pub name: String,
    pub air_date: Option<String>,
    pub overview: Option<String>,
    pub watched: bool,
}

/// Minimal UK broadcast/streaming schedule row needed to resolve episode air dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleFact {
    pub season_number: u32,
    pub episode_number: u32,
    pub episode_title: String,
    pub air_date: String,
    pub air_time: Option<String>,
    pub provider_id: String,
    pub network_name: Option<String>,
    pub is_enabled: bool,
}

/// Minimal UK linear EPG programme entry needed for Tier 2 schedule resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpgFact {
    pub channel_name: String,
    pub provider_id: String,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub sub_title: Option<String>,
    pub description: Option<String>,
    pub uk_air_date: String,
    pub uk_air_time: String,
    pub is_enabled: bool,
}

/// Pure fact bundle loaded for a single show prior to availability resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShowAvailabilityInput {
    pub show_id: String,
    pub show_title: Option<String>,
    pub origin_country: Option<String>,
    pub original_network: Option<String>,
    pub status: Option<String>,
    pub gb_providers: Vec<String>,
    pub season_gb_providers: HashMap<u32, Vec<String>>,
    pub enabled_subscriptions: HashSet<String>,
    pub episodes: Vec<EpisodeFact>,
    pub uk_schedule: Vec<ScheduleFact>,
    pub uk_epg: Vec<EpgFact>,
    pub tmdb_next_episode: Option<NextEpisodeAirInfo>,
}

/// Pure UK regional availability and watch-state resolver.
pub struct ShowAvailabilityResolver;

/// Converts Unix epoch seconds to the UK local calendar date (`Europe/London`, GMT/BST) in `YYYY-MM-DD` format.
pub fn uk_today_from_epoch_secs(epoch_secs: u64) -> String {
    let utc_days = (epoch_secs / 86_400) as i64;
    let (year, _, _) = civil_from_days(utc_days);

    // UK BST runs from 01:00 UTC on the last Sunday of March to 01:00 UTC on the last Sunday of October.
    let march31 = days_from_civil(year, 3, 31);
    let march31_dow = (march31 + 4).rem_euclid(7); // 0 = Sunday
    let last_sun_march = march31 - march31_dow;
    let bst_start_secs = (last_sun_march as u64) * 86_400 + 3_600;

    let oct31 = days_from_civil(year, 10, 31);
    let oct31_dow = (oct31 + 4).rem_euclid(7); // 0 = Sunday
    let last_sun_oct = oct31 - oct31_dow;
    let bst_end_secs = (last_sun_oct as u64) * 86_400 + 3_600;

    let uk_secs = if epoch_secs >= bst_start_secs && epoch_secs < bst_end_secs {
        epoch_secs + 3_600
    } else {
        epoch_secs
    };

    let (uk_y, uk_m, uk_d) = civil_from_days((uk_secs / 86_400) as i64);
    format!("{uk_y:04}-{uk_m:02}-{uk_d:02}")
}

/// Returns the current UK local calendar date (`Europe/London`) in `YYYY-MM-DD` format.
pub fn uk_today_date_string() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    uk_today_from_epoch_secs(secs)
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

/// Howard Hinnant's days-from-civil algorithm (days since 1970-01-01).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

fn normalize_iso_date(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.len() < 10 {
        return None;
    }
    let prefix = &trimmed[..10];
    let bytes = prefix.as_bytes();
    let valid = bytes[4] == b'-'
        && bytes[7] == b'-'
        && prefix[..4].bytes().all(|b| b.is_ascii_digit())
        && prefix[5..7].bytes().all(|b| b.is_ascii_digit())
        && prefix[8..10].bytes().all(|b| b.is_ascii_digit());
    if !valid {
        return None;
    }
    let month: u32 = prefix[5..7].parse().ok()?;
    let day: u32 = prefix[8..10].parse().ok()?;
    if (1..=12).contains(&month) && (1..=31).contains(&day) {
        Some(prefix.to_string())
    } else {
        None
    }
}

fn is_uk_origin_country(origin_country: Option<&str>) -> bool {
    match origin_country.map(str::trim).filter(|s| !s.is_empty()) {
        None => true,
        Some(raw) => raw
            .split([',', '/'])
            .map(str::trim)
            .any(|c| c.eq_ignore_ascii_case("GB") || c.eq_ignore_ascii_case("UK")),
    }
}

fn is_show_ended_or_canceled(status: Option<&str>) -> bool {
    matches!(
        status
            .map(str::trim)
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "ended" | "canceled" | "cancelled"
    )
}

fn canonicalize_provider_key(raw: &str) -> String {
    let clean = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match clean.as_str() {
        "now" => "now_tv".into(),
        "netflix" => "netflix_uk".into(),
        "prime_video" | "amazon_prime" | "amazon_prime_uk" => "prime_video_uk".into(),
        "disney_plus" => "disney_plus_uk".into(),
        "apple_tv" => "apple_tv_plus".into(),
        "paramount_plus_uk" | "paramount" => "paramount_plus".into(),
        "channel_4" => "channel4".into(),
        "channel_5" | "5" | "my5" => "channel5".into(),
        "sky" => "sky_tv".into(),
        "max" => "hbo_max".into(),
        _ => clean,
    }
}

struct ResolutionContext {
    is_uk_domestic: bool,
    is_ended_or_canceled: bool,
    origin_country_label: String,
    effective_gb_providers: Vec<String>,
    season_gb_providers: HashMap<u32, Vec<String>>,
    enabled_subscriptions: HashSet<String>,
    has_enabled_uk_provider: bool,
    day_and_date_provider_label: Option<String>,
    watch_on: Vec<String>,
    max_dated_season: Option<u32>,
    schedule_by_ep: HashMap<(u32, u32), Vec<ScheduleFact>>,
    epg_by_ep: HashMap<(u32, u32), Vec<EpgFact>>,
    max_enabled_epg_ep_by_season: HashMap<u32, (u32, String, String)>,
}

impl ResolutionContext {
    fn from_input(input: &ShowAvailabilityInput, regular_episodes: &[&EpisodeFact]) -> Self {
        let mut effective_gb_providers: Vec<String> = Vec::new();
        let mut seen_providers: HashSet<String> = HashSet::new();

        let mut push_provider = |raw: &str| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return;
            }
            let key = canonicalize_provider_key(trimmed);
            if seen_providers.insert(key) {
                effective_gb_providers.push(trimmed.to_string());
            }
        };

        for p in &input.gb_providers {
            push_provider(p);
        }

        let network_segments: Vec<&str> = input
            .original_network
            .as_deref()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        for seg in &network_segments {
            if let Some(inferred) =
                infer_uk_provider_from_network(seg, input.origin_country.as_deref())
            {
                push_provider(inferred);
            }
        }

        // Enabled watch_on labels ordered by canonical UK provider priority.
        let mut enabled_pairs: Vec<(u32, String, String)> = Vec::new();
        let mut seen_enabled: HashSet<String> = HashSet::new();
        for p in &effective_gb_providers {
            if matches_subscription(p, &input.enabled_subscriptions) {
                let canonical = canonicalize_provider_key(p);
                if seen_enabled.insert(canonical.clone()) {
                    let display = canonical_provider_display_name(&canonical)
                        .map(str::to_string)
                        .unwrap_or_else(|| p.clone());
                    let prio = canonical_display_priority(&canonical);
                    enabled_pairs.push((prio, canonical, display));
                }
            }
        }
        for s in &input.uk_schedule {
            if s.season_number > 0 && s.is_enabled {
                let canonical = canonicalize_provider_key(&s.provider_id);
                if seen_enabled.insert(canonical.clone()) {
                    let display = canonical_provider_display_name(&canonical)
                        .map(str::to_string)
                        .unwrap_or_else(|| s.provider_id.clone());
                    let prio = canonical_display_priority(&canonical);
                    enabled_pairs.push((prio, canonical, display));
                }
            }
        }
        for epg in &input.uk_epg {
            if epg.is_enabled {
                let canonical = canonicalize_provider_key(&epg.provider_id);
                if seen_enabled.insert(canonical.clone()) {
                    let display = canonical_provider_display_name(&canonical)
                        .map(str::to_string)
                        .unwrap_or_else(|| epg.channel_name.clone());
                    let prio = canonical_display_priority(&canonical);
                    enabled_pairs.push((prio, canonical, display));
                }
            }
        }
        enabled_pairs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        let watch_on: Vec<String> = enabled_pairs.iter().map(|p| p.2.clone()).collect();
        let has_enabled_uk_provider = !enabled_pairs.is_empty();

        // Check if original_network maps to an enabled global day-and-date SVOD.
        // Only fall back to series-level gb_providers for Disney-owned ABC originals
        // so US cable/broadcast shows with back-catalogue SVOD deals (e.g. FROM on
        // Netflix UK, Memory of a Killer on Prime Video UK) don't falsely claim
        // day-and-date release for future seasons.
        let has_global_svod_network = network_segments
            .iter()
            .any(|seg| is_global_svod_network(seg));
        let network_svod_label = network_segments.iter().find_map(|seg| {
            if is_global_svod_network(seg) {
                if let Some(inferred) =
                    infer_uk_provider_from_network(seg, input.origin_country.as_deref())
                {
                    if matches_subscription(inferred, &input.enabled_subscriptions) {
                        return canonical_provider_display_name(inferred)
                            .map(str::to_string)
                            .or_else(|| Some(seg.to_string()));
                    }
                }
            }
            None
        });
        let provider_svod_label = if !has_global_svod_network
            && network_segments
                .iter()
                .any(|seg| seg.eq_ignore_ascii_case("abc"))
        {
            enabled_pairs.iter().find_map(|(_, canonical, display)| {
                if canonical == "disney_plus_uk" {
                    Some(display.clone())
                } else {
                    None
                }
            })
        } else {
            None
        };
        let day_and_date_provider_label = network_svod_label.or(provider_svod_label);

        let is_uk_domestic = is_uk_origin_country(input.origin_country.as_deref())
            || network_segments
                .iter()
                .any(|seg| is_uk_domestic_network(seg));

        let max_dated_season = regular_episodes
            .iter()
            .filter(|e| normalize_iso_date(e.air_date.as_deref()).is_some())
            .map(|e| e.season_number)
            .max();

        let mut schedule_by_ep: HashMap<(u32, u32), Vec<ScheduleFact>> = HashMap::new();
        for item in &input.uk_schedule {
            if item.season_number == 0 {
                continue;
            }
            if normalize_iso_date(Some(&item.air_date)).is_some() {
                schedule_by_ep
                    .entry((item.season_number, item.episode_number))
                    .or_default()
                    .push(item.clone());
            }
        }
        for rows in schedule_by_ep.values_mut() {
            rows.sort_by(|a, b| a.air_date.cmp(&b.air_date));
        }

        let origin_country_label = input
            .origin_country
            .as_deref()
            .and_then(|raw| {
                raw.split([',', '/'])
                    .map(str::trim)
                    .find(|s| !s.is_empty())
                    .map(|s| s.to_ascii_uppercase())
            })
            .unwrap_or_else(|| "US".to_string());

        let is_ended_or_canceled = is_show_ended_or_canceled(input.status.as_deref());
        let skip_epg_matching = input.uk_epg.is_empty()
            || is_uk_domestic
            || day_and_date_provider_label.is_some()
            || is_ended_or_canceled;

        let mut epg_by_ep: HashMap<(u32, u32), Vec<EpgFact>> = HashMap::new();
        let mut max_enabled_epg_ep_by_season: HashMap<u32, (u32, String, String)> = HashMap::new();

        if !skip_epg_matching {
            let episode_titles: Vec<(u32, u32, &str)> = regular_episodes
                .iter()
                .map(|e| (e.season_number, e.episode_number, e.name.as_str()))
                .collect();

            let episode_overviews: Vec<(u32, u32, &str)> = regular_episodes
                .iter()
                .filter_map(|e| {
                    e.overview
                        .as_deref()
                        .map(str::trim)
                        .filter(|ov| !ov.is_empty())
                        .map(|ov| (e.season_number, e.episode_number, ov))
                })
                .collect();

            for epg in &input.uk_epg {
                let resolved_ep = match (epg.season_number, epg.episode_number) {
                    (Some(s), Some(e)) if s > 0 => Some((s, e)),
                    _ => {
                        let by_sub = epg
                            .sub_title
                            .as_deref()
                            .map(|s| s.trim().to_ascii_lowercase())
                            .filter(|norm_sub| {
                                !norm_sub.is_empty()
                                    && !norm_sub.starts_with("episode ")
                                    && norm_sub != "tba"
                                    && norm_sub != "pilot"
                            })
                            .and_then(|norm_sub| {
                                let matches: Vec<(u32, u32)> = regular_episodes
                                    .iter()
                                    .filter(|ep| ep.name.trim().to_ascii_lowercase() == norm_sub)
                                    .map(|ep| (ep.season_number, ep.episode_number))
                                    .collect();
                                if matches.len() == 1 {
                                    Some(matches[0])
                                } else {
                                    None
                                }
                            });

                        by_sub
                            .or_else(|| {
                                epg.description.as_deref().and_then(|desc| {
                                    crate::pure::xmltv::match_epg_description_title_to_episode(
                                        desc,
                                        &episode_titles,
                                    )
                                })
                            })
                            .or_else(|| {
                                epg.description.as_deref().and_then(|desc| {
                                    crate::pure::xmltv::match_epg_description_to_episode(
                                        desc,
                                        input.show_title.as_deref(),
                                        &episode_overviews,
                                    )
                                })
                            })
                    }
                };

                let Some((s, e)) = resolved_ep else {
                    continue;
                };

                let is_epg_enabled = epg.is_enabled
                    || matches_sky_linear_subscription(
                        &epg.provider_id,
                        &input.enabled_subscriptions,
                    );
                if is_epg_enabled {
                    if let Some(date) = normalize_iso_date(Some(&epg.uk_air_date)) {
                        max_enabled_epg_ep_by_season
                            .entry(s)
                            .and_modify(|cur| {
                                if e > cur.0 {
                                    *cur = (e, epg.channel_name.clone(), date.clone());
                                }
                            })
                            .or_insert_with(|| (e, epg.channel_name.clone(), date));
                    }
                }

                epg_by_ep.entry((s, e)).or_default().push(epg.clone());
            }

            for rows in epg_by_ep.values_mut() {
                rows.sort_by(|a, b| {
                    a.uk_air_date
                        .cmp(&b.uk_air_date)
                        .then_with(|| a.uk_air_time.cmp(&b.uk_air_time))
                });
            }
        }

        Self {
            is_uk_domestic,
            is_ended_or_canceled,
            origin_country_label,
            effective_gb_providers,
            season_gb_providers: input.season_gb_providers.clone(),
            enabled_subscriptions: input.enabled_subscriptions.clone(),
            has_enabled_uk_provider,
            day_and_date_provider_label,
            watch_on,
            max_dated_season,
            schedule_by_ep,
            epg_by_ep,
            max_enabled_epg_ep_by_season,
        }
    }

    fn resolve_epg_confirmed(
        &self,
        season_number: u32,
        episode_number: u32,
    ) -> Option<RegionalDate> {
        let epg_matches = self.epg_by_ep.get(&(season_number, episode_number))?;
        let enabled_epg = epg_matches.iter().find(|e| {
            e.is_enabled
                || matches_sky_linear_subscription(&e.provider_id, &self.enabled_subscriptions)
        });
        if let Some(epg) = enabled_epg {
            if let Some(date) = normalize_iso_date(Some(&epg.uk_air_date)) {
                return Some(RegionalDate::Confirmed {
                    date,
                    air_time: Some(epg.uk_air_time.clone()).filter(|t| !t.trim().is_empty()),
                    network_or_provider: Some(epg.channel_name.clone()),
                    source: DateSource::UkEpg,
                });
            }
            None
        } else {
            Some(RegionalDate::NotOnYourServices)
        }
    }

    fn resolve_episode_date(
        &self,
        season_number: u32,
        episode_number: u32,
        _episode_name: &str,
        tmdb_air_date: Option<&str>,
        uk_today: &str,
    ) -> RegionalDate {
        // Tier 1: Check TVMaze UK schedule_items for (s, e)
        if let Some(rows) = self.schedule_by_ep.get(&(season_number, episode_number)) {
            if let Some(enabled_row) = rows.iter().find(|r| r.is_enabled) {
                if let Some(date) = normalize_iso_date(Some(&enabled_row.air_date)) {
                    let label = enabled_row
                        .network_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .or_else(|| {
                            canonical_provider_display_name(&canonicalize_provider_key(
                                &enabled_row.provider_id,
                            ))
                            .map(str::to_string)
                        })
                        .or_else(|| Some(enabled_row.provider_id.clone()));
                    return RegionalDate::Confirmed {
                        date,
                        air_time: enabled_row
                            .air_time
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string),
                        network_or_provider: label,
                        source: DateSource::UkSchedule,
                    };
                }
            }
            // Rows exist for this episode in UK schedule, all on disabled providers.
            return RegionalDate::NotOnYourServices;
        }

        // Step 3: Placeholder stub with no TMDB air_date anywhere.
        let Some(tmdb_date) = normalize_iso_date(tmdb_air_date) else {
            if let Some(epg_res) = self.resolve_epg_confirmed(season_number, episode_number) {
                return epg_res;
            }
            return RegionalDate::Tba;
        };

        // Step 4: Known UK providers exist, none enabled by the user.
        if !self.effective_gb_providers.is_empty() && !self.has_enabled_uk_provider {
            if let Some(RegionalDate::Confirmed { .. }) =
                self.resolve_epg_confirmed(season_number, episode_number)
            {
                return self
                    .resolve_epg_confirmed(season_number, episode_number)
                    .unwrap_or(RegionalDate::NotOnYourServices);
            }
            return RegionalDate::NotOnYourServices;
        }

        // Step 5: UK domestic production or UK domestic commission broadcaster.
        if self.is_uk_domestic {
            return RegionalDate::Confirmed {
                date: tmdb_date,
                air_time: None,
                network_or_provider: self.watch_on.first().cloned(),
                source: DateSource::UkDomestic,
            };
        }

        // Step 6: Foreign show carried on an enabled global day-and-date SVOD.
        if self.has_enabled_uk_provider {
            if let Some(label) = &self.day_and_date_provider_label {
                return RegionalDate::Confirmed {
                    date: tmdb_date,
                    air_time: None,
                    network_or_provider: Some(label.clone()),
                    source: DateSource::DayAndDateSvod,
                };
            }
        }

        // Step 7: Foreign non-SVOD back-catalogue (prior seasons or Ended/Canceled) on enabled UK service.
        let is_prior_season = self
            .max_dated_season
            .map(|max_s| season_number < max_s)
            .unwrap_or(false);
        if self.has_enabled_uk_provider
            && (is_prior_season || self.is_ended_or_canceled)
            && tmdb_date.as_str() <= uk_today
        {
            return RegionalDate::Confirmed {
                date: tmdb_date,
                air_time: None,
                network_or_provider: self.watch_on.first().cloned(),
                source: DateSource::BackCatalogue,
            };
        }

        // Tier 2: Episode-matched UK XMLTV EPG (Sky One, Sky Showcase, Sky Max, etc.)
        if let Some(epg_res) = self.resolve_epg_confirmed(season_number, episode_number) {
            return epg_res;
        }
        if let Some((max_e, channel, epg_date)) =
            self.max_enabled_epg_ep_by_season.get(&season_number)
        {
            if episode_number < *max_e
                && tmdb_date.as_str() <= uk_today
                && tmdb_date.as_str() <= epg_date.as_str()
            {
                return RegionalDate::Confirmed {
                    date: tmdb_date,
                    air_time: None,
                    network_or_provider: Some(channel.clone()),
                    source: DateSource::BackCatalogue,
                };
            }
        }

        // Tier 3: UK Streaming / Simulcast Check via TMDB watch/providers across all enabled UK providers.
        // Only applies when the episode has already aired/dropped (tmdb_date <= uk_today), AND:
        // - explicit season-level TMDB `/season/{n}/watch/providers` is present for `season_number`, OR
        // - this is a single-season (Season 1) show where series-level providers unambiguously describe S1.
        // This prevents multi-season shows (e.g. Murdoch Mysteries S20, The Gilded Age S4) from falsely
        // flipping to AvailableNow just because prior seasons are on Sky/NOW/UKTV Play.
        if tmdb_date.as_str() <= uk_today {
            let candidate_providers: Option<&[String]> =
                if let Some(season_providers) = self.season_gb_providers.get(&season_number) {
                    Some(season_providers.as_slice())
                } else if season_number == 1 && self.max_dated_season == Some(1) {
                    Some(self.effective_gb_providers.as_slice())
                } else {
                    None
                };

            if let Some(providers) = candidate_providers {
                let mut seen_matched: HashSet<String> = HashSet::new();
                let mut matched_sorted: Vec<(u32, String, String)> = Vec::new();
                for p in providers {
                    if matches_subscription(p, &self.enabled_subscriptions) {
                        let canonical = canonicalize_provider_key(p);
                        if seen_matched.insert(canonical.clone()) {
                            let prio = canonical_display_priority(&canonical);
                            matched_sorted.push((prio, canonical, p.clone()));
                        }
                    }
                }
                matched_sorted.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

                if !matched_sorted.is_empty() {
                    let matched_raw: Vec<String> = matched_sorted
                        .iter()
                        .map(|(_, _, raw)| raw.clone())
                        .collect();
                    let label = if matched_raw.iter().all(|p| is_uk_ott_sky_provider(p)) {
                        format_uk_streaming_label(&matched_raw)
                    } else {
                        canonical_provider_display_name(&matched_sorted[0].1)
                            .map(str::to_string)
                            .unwrap_or_else(|| matched_sorted[0].2.clone())
                    };
                    return RegionalDate::Confirmed {
                        date: tmdb_date,
                        air_time: None,
                        network_or_provider: Some(label),
                        source: DateSource::UkStreamingProvider,
                    };
                }
            }
        }

        // Tier 4: Canonical origin air date fallback (does NOT block episode tracking)
        RegionalDate::OriginDateOnly {
            origin_country: self.origin_country_label.clone(),
            date: tmdb_date,
        }
    }
}

fn is_confirmed_on_or_before(date: &RegionalDate, uk_today: &str) -> bool {
    matches!(date, RegionalDate::Confirmed { date, .. } if date.as_str() <= uk_today)
}

fn date_if_confirmed(date: &RegionalDate) -> Option<String> {
    match date {
        RegionalDate::Confirmed { date, .. } => Some(date.clone()),
        _ => None,
    }
}

impl ShowAvailabilityResolver {
    /// Resolves canonical UK regional availability, category, card badge, progress, and hero state.
    pub fn resolve(input: &ShowAvailabilityInput, uk_today: &str) -> ShowAvailability {
        let mut regular_episodes: Vec<&EpisodeFact> = input
            .episodes
            .iter()
            .filter(|e| e.season_number > 0)
            .collect();
        regular_episodes.sort_by_key(|e| (e.season_number, e.episode_number));

        let ctx = ResolutionContext::from_input(input, &regular_episodes);
        let has_any_dated_episodes =
            ctx.max_dated_season.is_some() || !ctx.schedule_by_ep.is_empty();

        let mut episode_status: BTreeMap<(u32, u32), RegionalDate> = BTreeMap::new();
        for ep in &regular_episodes {
            let status = ctx.resolve_episode_date(
                ep.season_number,
                ep.episode_number,
                &ep.name,
                ep.air_date.as_deref(),
                uk_today,
            );
            episode_status.insert((ep.season_number, ep.episode_number), status);
        }

        let watched_episodes = regular_episodes.iter().filter(|e| e.watched).count() as u32;
        let available_or_watched = regular_episodes
            .iter()
            .filter(|ep| {
                ep.watched
                    || episode_status
                        .get(&(ep.season_number, ep.episode_number))
                        .map(|rd| is_confirmed_on_or_before(rd, uk_today))
                        .unwrap_or(false)
            })
            .count() as u32;

        // If a catalog entry has no dated episodes anywhere (e.g., synthetic undated fixture),
        // treat its regular episodes as the denominator rather than collapsing them as future TBA stubs.
        let total_episodes = if has_any_dated_episodes {
            available_or_watched
        } else {
            regular_episodes.len() as u32
        };

        let percentage = if total_episodes > 0 {
            (((watched_episodes as f64 / total_episodes as f64) * 100.0).min(100.0)) as f32
        } else {
            0.0_f32
        };
        let is_completed = total_episodes > 0 && watched_episodes >= total_episodes;

        let all_available_confirmed_watched = !regular_episodes.iter().any(|ep| {
            !ep.watched
                && episode_status
                    .get(&(ep.season_number, ep.episode_number))
                    .map(|rd| is_confirmed_on_or_before(rd, uk_today))
                    .unwrap_or(false)
        });

        let first_unwatched = if has_any_dated_episodes {
            regular_episodes.iter().find(|ep| {
                !ep.watched
                    && !matches!(
                        episode_status.get(&(ep.season_number, ep.episode_number)),
                        Some(RegionalDate::Tba)
                    )
            })
        } else {
            regular_episodes.iter().find(|ep| !ep.watched)
        };

        // Handle unstarted series whose only episodes are TBA placeholders (has_any_dated_episodes == false and !is_ended_or_canceled).
        let unstarted_tba =
            if first_unwatched.is_none() && watched_episodes == 0 && !ctx.is_ended_or_canceled {
                regular_episodes.iter().find(|ep| !ep.watched)
            } else {
                None
            };

        let selected_next = first_unwatched.or(unstarted_tba);

        let (category, badge, is_caught_up, lacks_confirmed_uk_schedule, next_to_watch) =
            match selected_next {
                None => {
                    if ctx.is_ended_or_canceled && !regular_episodes.is_empty() {
                        (
                            WatchCategory::Completed,
                            AvailabilityBadge::Ended,
                            false,
                            false,
                            None,
                        )
                    } else if regular_episodes.is_empty() {
                        if ctx.is_ended_or_canceled {
                            (
                                WatchCategory::Completed,
                                AvailabilityBadge::Ended,
                                false,
                                false,
                                None,
                            )
                        } else {
                            (
                                WatchCategory::AwaitingUkDate { in_progress: false },
                                AvailabilityBadge::None,
                                false,
                                false,
                                None,
                            )
                        }
                    } else {
                        (
                            WatchCategory::CaughtUp,
                            AvailabilityBadge::CaughtUp,
                            true,
                            false,
                            None,
                        )
                    }
                }
                Some(ep) => {
                    let regional_date = episode_status
                        .get(&(ep.season_number, ep.episode_number))
                        .cloned()
                        .unwrap_or(RegionalDate::Unconfirmed);
                    let next_avail = EpisodeAvailability {
                        season_number: ep.season_number,
                        episode_number: ep.episode_number,
                        title: ep.name.clone(),
                        regional_date: regional_date.clone(),
                    };
                    let in_progress = watched_episodes > 0;
                    let caught_up_so_far =
                        in_progress && all_available_confirmed_watched && !ctx.is_ended_or_canceled;

                    match &regional_date {
                        RegionalDate::Confirmed {
                            date,
                            air_time,
                            network_or_provider,
                            source: DateSource::UkEpg,
                        } => {
                            let badge = AvailabilityBadge::LinearBroadcast {
                                channel: network_or_provider
                                    .clone()
                                    .unwrap_or_else(|| "Sky One".to_string()),
                                air_date: date.clone(),
                                air_time: air_time.clone().unwrap_or_default(),
                            };
                            let category = if date.as_str() <= uk_today {
                                WatchCategory::AvailableNow { in_progress }
                            } else {
                                WatchCategory::AiringSoon { date: date.clone() }
                            };
                            let caught_up = if date.as_str() <= uk_today {
                                false
                            } else {
                                caught_up_so_far
                            };
                            (category, badge, caught_up, false, Some(next_avail))
                        }
                        RegionalDate::Confirmed { date, .. } if date.as_str() <= uk_today => (
                            WatchCategory::AvailableNow { in_progress },
                            AvailabilityBadge::AvailableNow,
                            false,
                            false,
                            Some(next_avail),
                        ),
                        RegionalDate::Confirmed { date, .. } => (
                            WatchCategory::AiringSoon { date: date.clone() },
                            AvailabilityBadge::Drops(date.clone()),
                            caught_up_so_far,
                            false,
                            Some(next_avail),
                        ),
                        RegionalDate::OriginDateOnly {
                            origin_country,
                            date,
                        } => (
                            WatchCategory::AwaitingUkDate { in_progress },
                            AvailabilityBadge::OriginDateFallback {
                                origin_country: origin_country.clone(),
                                air_date: date.clone(),
                                has_aired: date.as_str() <= uk_today,
                            },
                            caught_up_so_far,
                            true,
                            Some(next_avail),
                        ),
                        RegionalDate::Unconfirmed | RegionalDate::Tba => {
                            let is_undated_catalog = !has_any_dated_episodes;
                            (
                                WatchCategory::AwaitingUkDate { in_progress },
                                if is_undated_catalog {
                                    AvailabilityBadge::None
                                } else {
                                    AvailabilityBadge::UkDateUnconfirmed
                                },
                                if is_undated_catalog {
                                    false
                                } else {
                                    caught_up_so_far
                                },
                                !is_undated_catalog,
                                Some(next_avail),
                            )
                        }
                        RegionalDate::NotOnYourServices => (
                            WatchCategory::NotOnYourServices { in_progress },
                            AvailabilityBadge::NotOnYourServices,
                            caught_up_so_far,
                            false,
                            Some(next_avail),
                        ),
                    }
                }
            };

        let up_next = next_to_watch.as_ref().map(|n| UpNextEpisode {
            season_number: n.season_number,
            episode_number: n.episode_number,
            title: n.title.clone(),
            air_date: date_if_confirmed(&n.regional_date),
        });

        // Compute hero `next_uk_release`: earliest regular episode across episodes, schedule_items,
        // and tmdb_next_episode whose resolved RegionalDate is Confirmed with date >= uk_today.
        let next_uk_release =
            resolve_next_uk_release(input, &regular_episodes, &episode_status, &ctx, uk_today);

        ShowAvailability {
            show_id: input.show_id.clone(),
            category,
            badge,
            is_caught_up,
            lacks_confirmed_uk_schedule,
            next_to_watch,
            next_uk_release,
            watch_on: ctx.watch_on,
            progress: ShowProgress {
                total_episodes,
                watched_episodes,
                percentage,
                up_next,
                is_completed,
            },
            episode_status,
        }
    }
}

fn resolve_next_uk_release(
    input: &ShowAvailabilityInput,
    regular_episodes: &[&EpisodeFact],
    episode_status: &BTreeMap<(u32, u32), RegionalDate>,
    ctx: &ResolutionContext,
    uk_today: &str,
) -> Option<NextEpisodeAirInfo> {
    let mut candidates: Vec<NextEpisodeAirInfo> = Vec::new();
    let mut seen_keys: HashSet<(u32, u32)> = HashSet::new();

    for ep in regular_episodes {
        if let Some(RegionalDate::Confirmed {
            date,
            air_time,
            network_or_provider,
            ..
        }) = episode_status.get(&(ep.season_number, ep.episode_number))
        {
            if date.as_str() >= uk_today {
                seen_keys.insert((ep.season_number, ep.episode_number));
                candidates.push(NextEpisodeAirInfo {
                    season_number: ep.season_number,
                    episode_number: ep.episode_number,
                    name: ep.name.clone(),
                    air_date: date.clone(),
                    air_time: air_time.clone(),
                    network_name: network_or_provider
                        .clone()
                        .or_else(|| ctx.watch_on.first().cloned()),
                });
            }
        }
    }

    // Include enabled future schedule_items not yet present in `episodes`.
    for sched in &input.uk_schedule {
        if sched.season_number == 0 || sched.episode_number == 0 || !sched.is_enabled {
            continue;
        }
        let key = (sched.season_number, sched.episode_number);
        if seen_keys.contains(&key) {
            continue;
        }
        let regional = ctx.resolve_episode_date(
            sched.season_number,
            sched.episode_number,
            &sched.episode_title,
            None,
            uk_today,
        );
        if let RegionalDate::Confirmed {
            date,
            air_time,
            network_or_provider,
            ..
        } = regional
        {
            if date.as_str() >= uk_today {
                seen_keys.insert(key);
                candidates.push(NextEpisodeAirInfo {
                    season_number: sched.season_number,
                    episode_number: sched.episode_number,
                    name: sched.episode_title.clone(),
                    air_date: date,
                    air_time,
                    network_name: network_or_provider.or_else(|| ctx.watch_on.first().cloned()),
                });
            }
        }
    }

    // Include enabled future numbered uk_epg items not yet present in `episodes`.
    // Global day-and-date SVOD originals (Netflix/Prime/Disney+/Apple TV+) do not premiere on UK linear TV.
    if ctx.day_and_date_provider_label.is_none() {
        for epg in &input.uk_epg {
            let (Some(s), Some(e)) = (epg.season_number, epg.episode_number) else {
                continue;
            };
            if s == 0 {
                continue;
            }
            let is_enabled = epg.is_enabled
                || matches_sky_linear_subscription(&epg.provider_id, &ctx.enabled_subscriptions);
            if !is_enabled {
                continue;
            }
            if let Some(date) = normalize_iso_date(Some(&epg.uk_air_date)) {
                if date.as_str() >= uk_today && seen_keys.insert((s, e)) {
                    candidates.push(NextEpisodeAirInfo {
                        season_number: s,
                        episode_number: e,
                        name: epg
                            .sub_title
                            .clone()
                            .unwrap_or_else(|| format!("Episode {e}")),
                        air_date: date,
                        air_time: Some(epg.uk_air_time.clone()).filter(|t| !t.trim().is_empty()),
                        network_name: Some(epg.channel_name.clone()),
                    });
                }
            }
        }
    }

    // Include tmdb_next_episode if it is not already covered by `episodes`/`schedule_items`.
    if let Some(tmdb_next) = &input.tmdb_next_episode {
        let key = (tmdb_next.season_number, tmdb_next.episode_number);
        if tmdb_next.season_number > 0 && !seen_keys.contains(&key) {
            let regional = ctx.resolve_episode_date(
                tmdb_next.season_number,
                tmdb_next.episode_number,
                &tmdb_next.name,
                Some(&tmdb_next.air_date),
                uk_today,
            );
            if let RegionalDate::Confirmed {
                date,
                air_time,
                network_or_provider,
                ..
            } = regional
            {
                if date.as_str() >= uk_today {
                    candidates.push(NextEpisodeAirInfo {
                        season_number: tmdb_next.season_number,
                        episode_number: tmdb_next.episode_number,
                        name: tmdb_next.name.clone(),
                        air_date: date,
                        air_time: air_time.or_else(|| tmdb_next.air_time.clone()),
                        network_name: network_or_provider.or_else(|| ctx.watch_on.first().cloned()),
                    });
                }
            }
        }
    }

    candidates.sort_by(|a, b| {
        a.air_date
            .cmp(&b.air_date)
            .then_with(|| a.season_number.cmp(&b.season_number))
            .then_with(|| a.episode_number.cmp(&b.episode_number))
    });
    let mut chosen = candidates.into_iter().next()?;
    let needs_time = chosen.air_time.is_none();
    let needs_network = chosen.network_name.is_none();
    if needs_time || needs_network {
        let mut fallback_sched: Vec<&ScheduleFact> = input
            .uk_schedule
            .iter()
            .filter(|s| s.season_number > 0 && (s.is_enabled || ctx.is_uk_domestic))
            .collect();
        fallback_sched.sort_by(|a, b| b.air_date.cmp(&a.air_date));
        if let Some(latest) = fallback_sched.into_iter().find(|s| {
            s.air_time.as_deref().is_some_and(|t| !t.trim().is_empty())
                || s.network_name
                    .as_deref()
                    .is_some_and(|n| !n.trim().is_empty())
        }) {
            if needs_time {
                chosen.air_time = latest
                    .air_time
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string);
            }
            if let Some(linear_net) = latest
                .network_name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
            {
                if needs_network || needs_time {
                    chosen.network_name = Some(linear_net.to_string());
                }
            }
        }
    }
    Some(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subs(items: &[&str]) -> HashSet<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    fn ep(s: u32, e: u32, name: &str, date: Option<&str>, watched: bool) -> EpisodeFact {
        EpisodeFact {
            season_number: s,
            episode_number: e,
            name: name.into(),
            air_date: date.map(str::to_string),
            overview: None,
            watched,
        }
    }

    fn ep_with_overview(
        s: u32,
        e: u32,
        name: &str,
        date: Option<&str>,
        overview: &str,
        watched: bool,
    ) -> EpisodeFact {
        EpisodeFact {
            season_number: s,
            episode_number: e,
            name: name.into(),
            air_date: date.map(str::to_string),
            overview: Some(overview.into()),
            watched,
        }
    }

    #[test]
    fn uk_today_handles_gmt_and_bst_transitions() {
        // 2026 BST starts 2026-03-29 01:00 UTC -> 02:00 BST
        // 2026 BST ends   2026-10-25 01:00 UTC -> 01:00 GMT
        // Midnight-boundary check during BST: 2026-06-15T23:30:00Z == 2026-06-16 00:30 BST
        let june_2330_utc = (days_from_civil(2026, 6, 15) as u64) * 86_400 + 23 * 3_600 + 1_800;
        assert_eq!(uk_today_from_epoch_secs(june_2330_utc), "2026-06-16");

        // Same late hour during GMT: 2026-11-18T23:30:00Z == 2026-11-18 23:30 GMT
        let nov_2330_utc = (days_from_civil(2026, 11, 18) as u64) * 86_400 + 23 * 3_600 + 1_800;
        assert_eq!(uk_today_from_epoch_secs(nov_2330_utc), "2026-11-18");

        // Spring forward night just before 01:00 UTC and at 23:30 UTC on transition day
        let mar29_0030_utc = (days_from_civil(2026, 3, 29) as u64) * 86_400 + 1_800;
        assert_eq!(uk_today_from_epoch_secs(mar29_0030_utc), "2026-03-29");
        let mar29_2330_utc = (days_from_civil(2026, 3, 29) as u64) * 86_400 + 23 * 3_600 + 1_800;
        assert_eq!(uk_today_from_epoch_secs(mar29_2330_utc), "2026-03-30");

        // Fall back night: 2026-10-25 00:30 UTC is 01:30 BST (same date), 23:30 UTC is GMT (same date)
        let oct25_2330_utc = (days_from_civil(2026, 10, 25) as u64) * 86_400 + 23 * 3_600 + 1_800;
        assert_eq!(uk_today_from_epoch_secs(oct25_2330_utc), "2026-10-25");
    }

    #[test]
    fn high_potential_226637_resolves_to_airing_soon_and_caught_up() {
        let mut episodes = Vec::new();
        for e in 1..=13 {
            episodes.push(ep(1, e, &format!("S1E{e}"), Some("2025-01-15"), true));
        }
        for e in 1..=15 {
            episodes.push(ep(2, e, &format!("S2E{e}"), Some("2026-03-10"), true));
        }
        episodes.push(ep(3, 1, "Garage Band", Some("2027-01-05"), false));

        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "226637".into(),
                origin_country: Some("US".into()),
                original_network: Some("ABC".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["disney_plus_uk".into()],
                enabled_subscriptions: subs(&["disney_plus_uk"]),
                episodes,
                uk_schedule: vec![],
                tmdb_next_episode: Some(NextEpisodeAirInfo {
                    season_number: 3,
                    episode_number: 1,
                    name: "Garage Band".into(),
                    air_date: "2027-01-05".into(),
                    air_time: None,
                    network_name: None,
                }),
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AiringSoon {
                date: "2027-01-05".into()
            }
        );
        assert_eq!(avail.badge, AvailabilityBadge::Drops("2027-01-05".into()));
        assert!(!avail.is_up_next_ready());
        assert!(avail.is_caught_up);
        assert!(!avail.lacks_confirmed_uk_schedule);
        assert_eq!(avail.progress.percentage, 100.0);
        assert_eq!(avail.progress.watched_episodes, 28);
        assert_eq!(avail.progress.total_episodes, 28);
        let next = avail.next_to_watch.unwrap();
        assert_eq!((next.season_number, next.episode_number), (3, 1));
        assert_eq!(next.title, "Garage Band");
        let release = avail.next_uk_release.unwrap();
        assert_eq!((release.season_number, release.episode_number), (3, 1));
        assert_eq!(release.air_date, "2027-01-05");
        assert_eq!(release.network_name.as_deref(), Some("Disney+ UK"));
    }

    #[test]
    fn lioness_113962_paramount_plus_is_day_and_date_available_now() {
        let mut episodes = Vec::new();
        for e in 1..=8 {
            episodes.push(ep(1, e, &format!("S1E{e}"), Some("2023-08-01"), true));
        }
        for e in 1..=8 {
            episodes.push(ep(2, e, &format!("S2E{e}"), Some("2024-11-01"), true));
        }
        for e in 1..=8 {
            episodes.push(ep(3, e, &format!("S3E{e}"), Some("2026-08-02"), false));
        }
        episodes[16].name = "The Spider and the Fly".into();

        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "113962".into(),
                origin_country: Some("US".into()),
                original_network: Some("Paramount+".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["paramount_plus".into(), "itvx".into()],
                enabled_subscriptions: subs(&["paramount_plus", "itvx"]),
                episodes,
                uk_schedule: vec![],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: true }
        );
        assert_eq!(avail.badge, AvailabilityBadge::AvailableNow);
        assert!(avail.is_up_next_ready());
        assert!(!avail.is_caught_up);
        assert!(!avail.lacks_confirmed_uk_schedule);
        assert_eq!(avail.progress.total_episodes, 24);
        assert_eq!(avail.progress.watched_episodes, 16);
        let next = avail.next_to_watch.unwrap();
        assert_eq!((next.season_number, next.episode_number), (3, 1));
        assert_eq!(next.title, "The Spider and the Fly");
        assert!(matches!(
            next.regional_date,
            RegionalDate::Confirmed {
                source: DateSource::DayAndDateSvod,
                ..
            }
        ));
    }

    #[test]
    fn murdoch_mysteries_12786_unconfirmed_s20_keeps_back_catalogue_confirmed() {
        let mut episodes = Vec::new();
        for s in 1..=19 {
            episodes.push(ep(s, 1, &format!("S{s}E1"), Some("2025-10-01"), true));
        }
        episodes.push(ep(20, 1, "The Maltese Falconer", Some("2026-10-05"), false));
        episodes.push(ep(20, 2, "Ep 2", Some("2026-10-12"), false));

        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "12786".into(),
                origin_country: Some("CA".into()),
                original_network: Some("CBC Television".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["sky_tv".into()],
                enabled_subscriptions: subs(&["sky_tv"]),
                episodes,
                uk_schedule: vec![],
                tmdb_next_episode: Some(NextEpisodeAirInfo {
                    season_number: 20,
                    episode_number: 3,
                    name: "Upcoming CA Ep".into(),
                    air_date: "2026-11-23".into(),
                    air_time: None,
                    network_name: None,
                }),
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AwaitingUkDate { in_progress: true }
        );
        assert_eq!(
            avail.badge,
            AvailabilityBadge::OriginDateFallback {
                origin_country: "CA".into(),
                air_date: "2026-10-05".into(),
                has_aired: true,
            }
        );
        assert!(!avail.is_up_next_ready());
        assert!(avail.is_caught_up);
        assert!(avail.lacks_confirmed_uk_schedule);
        assert_eq!(avail.progress.percentage, 100.0);
        assert_eq!(avail.next_uk_release, None);
        assert_eq!(
            avail.episode_status.get(&(20, 1)),
            Some(&RegionalDate::OriginDateOnly {
                origin_country: "CA".into(),
                date: "2026-10-05".into(),
            })
        );
        assert!(matches!(
            avail.episode_status.get(&(19, 1)),
            Some(RegionalDate::Confirmed {
                source: DateSource::BackCatalogue,
                ..
            })
        ));
    }

    #[test]
    fn return_to_paradise_244978_bbc_domestic_network_available_now_no_future_banner() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "244978".into(),
                origin_country: Some("AU".into()),
                original_network: Some("BBC One".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["bbc_iplayer".into(), "sky_tv".into()],
                enabled_subscriptions: subs(&["bbc_iplayer", "sky_tv"]),
                episodes: vec![
                    ep(1, 1, "S1E1", Some("2024-11-01"), true),
                    ep(2, 1, "S2E1", Some("2025-11-01"), true),
                    ep(3, 1, "S3E1", Some("2026-11-06"), false),
                ],
                uk_schedule: vec![ScheduleFact {
                    season_number: 3,
                    episode_number: 1,
                    episode_title: "S3E1".into(),
                    air_date: "2026-11-06".into(),
                    air_time: Some("20:00".into()),
                    provider_id: "bbc_iplayer".into(),
                    network_name: Some("BBC One".into()),
                    is_enabled: true,
                }],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: true }
        );
        assert_eq!(avail.badge, AvailabilityBadge::AvailableNow);
        assert!(!avail.lacks_confirmed_uk_schedule);
        assert_eq!(avail.next_uk_release, None);
    }

    #[test]
    fn season_zero_excluded_and_tba_stub_does_not_block_caught_up() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "245703".into(),
                origin_country: Some("GB".into()),
                original_network: Some("Netflix".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["netflix_uk".into()],
                enabled_subscriptions: subs(&["netflix_uk"]),
                episodes: vec![
                    ep(0, 1, "Special Trailer", Some("2025-05-01"), false),
                    ep(1, 1, "Ep 1", Some("2025-05-29"), true),
                    ep(2, 1, "TBA Future Ep", None, false),
                ],
                uk_schedule: vec![],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert!(!avail.episode_status.contains_key(&(0, 1)));
        assert_eq!(avail.category, WatchCategory::CaughtUp);
        assert_eq!(avail.badge, AvailabilityBadge::CaughtUp);
        assert!(avail.is_caught_up);
        assert!(!avail.lacks_confirmed_uk_schedule);
        assert_eq!(avail.next_to_watch, None);
        assert_eq!(avail.progress.percentage, 100.0);
        assert_eq!(avail.progress.watched_episodes, 1);
        assert_eq!(avail.progress.total_episodes, 1);
    }

    #[test]
    fn rings_of_power_ignores_season_0_and_picks_today_uk_release_for_hero() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "84773".into(),
                origin_country: Some("US".into()),
                original_network: Some("Amazon".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["prime_video_uk".into()],
                enabled_subscriptions: subs(&["prime_video_uk"]),
                episodes: vec![
                    ep(0, 1, "Behind the Scenes", Some("2022-09-01"), false),
                    ep(1, 1, "Shadow of the Past", Some("2022-09-02"), true),
                    ep(3, 1, "S3E1", Some("2026-11-11"), false),
                    ep(3, 5, "S3E5", Some("2026-11-18"), false),
                ],
                uk_schedule: vec![],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: true }
        );
        assert_eq!(avail.next_to_watch.as_ref().unwrap().season_number, 3);
        assert_eq!(avail.next_to_watch.as_ref().unwrap().episode_number, 1);
        let release = avail.next_uk_release.unwrap();
        assert_eq!((release.season_number, release.episode_number), (3, 5));
        assert_eq!(release.air_date, "2026-11-18");
        assert_eq!(release.network_name.as_deref(), Some("Prime Video UK"));
    }

    #[test]
    fn gilded_age_hbo_on_sky_keeps_s4_unconfirmed_without_uk_schedule() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "81723".into(),
                origin_country: Some("US".into()),
                original_network: Some("HBO".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["sky_tv".into()],
                enabled_subscriptions: subs(&["sky_tv"]),
                episodes: vec![
                    ep(0, 1, "Recap", Some("2024-01-01"), false),
                    ep(1, 1, "S1E1", Some("2022-01-24"), true),
                    ep(3, 8, "S3E8", Some("2025-08-10"), true),
                    ep(4, 1, "Ring the Bells", Some("2026-09-01"), false),
                ],
                uk_schedule: vec![],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AwaitingUkDate { in_progress: true }
        );
        assert_eq!(
            avail.badge,
            AvailabilityBadge::OriginDateFallback {
                origin_country: "US".into(),
                air_date: "2026-09-01".into(),
                has_aired: true,
            }
        );
        assert!(avail.is_caught_up);
        assert!(avail.lacks_confirmed_uk_schedule);
        assert_eq!(avail.progress.percentage, 100.0);
        assert_eq!(avail.next_uk_release, None);
    }

    #[test]
    fn disabled_providers_only_resolves_to_not_on_your_services() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "999".into(),
                origin_country: Some("GB".into()),
                original_network: Some("Netflix".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["netflix_uk".into()],
                enabled_subscriptions: subs(&["bbc_iplayer"]),
                episodes: vec![ep(1, 1, "Ep 1", Some("2026-10-01"), false)],
                uk_schedule: vec![],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::NotOnYourServices { in_progress: false }
        );
        assert_eq!(avail.badge, AvailabilityBadge::NotOnYourServices);
        assert!(!avail.lacks_confirmed_uk_schedule);
        assert!(avail.watch_on.is_empty());
        assert_eq!(avail.next_uk_release, None);
    }

    #[test]
    fn ended_and_all_watched_resolves_to_completed() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "1396".into(),
                origin_country: Some("US".into()),
                original_network: Some("AMC".into()),
                status: Some("Ended".into()),
                gb_providers: vec!["netflix_uk".into()],
                enabled_subscriptions: subs(&["netflix_uk"]),
                episodes: vec![
                    ep(0, 1, "Special", Some("2013-01-01"), false),
                    ep(1, 1, "Pilot", Some("2008-01-20"), true),
                    ep(5, 16, "Felina", Some("2013-09-29"), true),
                ],
                uk_schedule: vec![],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(avail.category, WatchCategory::Completed);
        assert_eq!(avail.badge, AvailabilityBadge::Ended);
        assert!(!avail.is_caught_up);
        assert_eq!(avail.progress.percentage, 100.0);
        assert!(avail.progress.is_completed);
    }

    #[test]
    fn ahsoka_114461_ignores_season_0_and_resolves_to_airing_soon() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "114461".into(),
                origin_country: Some("US".into()),
                original_network: Some("Disney+".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["disney_plus_uk".into()],
                enabled_subscriptions: subs(&["disney_plus_uk"]),
                episodes: vec![
                    ep(0, 1, "Special 1", Some("2023-08-22"), false),
                    ep(0, 2, "Special 2", Some("2023-08-22"), false),
                    ep(
                        1,
                        1,
                        "Part One: Master and Apprentice",
                        Some("2023-08-22"),
                        true,
                    ),
                    ep(2, 1, "Episode 1", Some("2027-01-20"), false),
                ],
                uk_schedule: vec![],
                ..Default::default()
            },
            "2026-11-18",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AiringSoon {
                date: "2027-01-20".into()
            }
        );
        assert_eq!(avail.badge, AvailabilityBadge::Drops("2027-01-20".into()));
        assert!(avail.is_caught_up);
        assert!(!avail.lacks_confirmed_uk_schedule);
        assert_eq!(avail.progress.percentage, 100.0);
        assert_eq!(
            avail
                .next_uk_release
                .as_ref()
                .and_then(|n| n.network_name.as_deref()),
            Some("Disney+ UK")
        );
    }

    #[test]
    fn decision_table_steps_1_2_7_and_channel_5_alias() {
        // Step 1 & 7 & alias "5": Foreign non-SVOD show on enabled sky_tv + enabled "5" (channel5)
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "foreign-uk-sched".into(),
                origin_country: Some("CA".into()),
                original_network: Some("CBC".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["sky_tv".into(), "channel5".into()],
                enabled_subscriptions: subs(&["sky_tv", "5"]),
                episodes: vec![
                    ep(1, 1, "Prior Unwatched", Some("2025-05-01"), false),
                    ep(2, 1, "Confirmed By UK Sched", Some("2026-10-01"), false),
                    ep(2, 2, "Unconfirmed Ep", Some("2026-10-08"), false),
                ],
                uk_schedule: vec![ScheduleFact {
                    season_number: 2,
                    episode_number: 1,
                    episode_title: "Confirmed By UK Sched".into(),
                    air_date: "2026-11-17".into(),
                    air_time: Some("21:00".into()),
                    provider_id: "channel5".into(),
                    network_name: Some("Channel 5".into()),
                    is_enabled: true,
                }],
                ..Default::default()
            },
            "2026-11-18",
        );

        // Unstarted prior season < max_dated_season -> BackCatalogue AvailableNow { in_progress: false }
        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: false }
        );
        assert!(matches!(
            avail.episode_status.get(&(1, 1)),
            Some(RegionalDate::Confirmed {
                source: DateSource::BackCatalogue,
                ..
            })
        ));
        assert!(matches!(
            avail.episode_status.get(&(2, 1)),
            Some(RegionalDate::Confirmed {
                source: DateSource::UkSchedule,
                date,
                ..
            }) if date == "2026-11-17"
        ));
        assert_eq!(
            avail.episode_status.get(&(2, 2)),
            Some(&RegionalDate::OriginDateOnly {
                origin_country: "CA".into(),
                date: "2026-10-08".into(),
            })
        );

        // Step 2: schedule on disabled provider only -> NotOnYourServices
        let disabled_sched = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "sched-disabled".into(),
                origin_country: Some("GB".into()),
                original_network: Some("Sky Atlantic".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["sky_tv".into(), "now_tv".into()],
                enabled_subscriptions: subs(&["sky_tv"]),
                episodes: vec![ep(1, 1, "Ep 1", Some("2026-11-01"), false)],
                uk_schedule: vec![ScheduleFact {
                    season_number: 1,
                    episode_number: 1,
                    episode_title: "Ep 1".into(),
                    air_date: "2026-11-15".into(),
                    air_time: Some("21:00".into()),
                    provider_id: "now_tv".into(),
                    network_name: Some("NOW".into()),
                    is_enabled: false,
                }],
                ..Default::default()
            },
            "2026-11-18",
        );
        assert_eq!(
            disabled_sched.episode_status.get(&(1, 1)),
            Some(&RegionalDate::NotOnYourServices)
        );
    }

    #[test]
    fn swat_exiles_sky_one_epg_resolves_tier_2_linear_broadcast() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "292742".into(),
                origin_country: Some("US".into()),
                original_network: Some("STARZ".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec![],
                enabled_subscriptions: subs(&["sky_tv"]),
                episodes: vec![
                    ep(1, 1, "Clean Entry", Some("2026-09-25"), false),
                    ep(1, 2, "Take the Shot", Some("2026-10-02"), false),
                ],
                uk_schedule: vec![],
                uk_epg: vec![EpgFact {
                    channel_name: "Sky One".into(),
                    provider_id: "sky_tv".into(),
                    season_number: Some(1),
                    episode_number: Some(1),
                    sub_title: Some("Clean Entry".into()),
                    description: None,
                    uk_air_date: "2026-12-03".into(), // Thursday
                    uk_air_time: "21:00".into(),
                    is_enabled: true,
                }],
                ..Default::default()
            },
            "2026-12-01",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AiringSoon {
                date: "2026-12-03".into()
            }
        );
        assert_eq!(
            avail.badge,
            AvailabilityBadge::LinearBroadcast {
                channel: "Sky One".into(),
                air_date: "2026-12-03".into(),
                air_time: "21:00".into(),
            }
        );
        assert_eq!(
            avail.badge.display_label().as_deref(),
            Some("Sky One • Thu, 21:00")
        );
        assert!(!avail.lacks_confirmed_uk_schedule);
        let release = avail.next_uk_release.unwrap();
        assert_eq!(release.network_name.as_deref(), Some("Sky One"));
        assert_eq!(release.air_time.as_deref(), Some("21:00"));
        assert_eq!(release.air_date, "2026-12-03");
    }

    #[test]
    fn gilded_age_s4_resolves_tier_3_only_with_season_level_confirmation() {
        let mut season_gb_providers = HashMap::new();
        season_gb_providers.insert(4, vec!["now_tv".into(), "sky_tv".into()]);

        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "81723".into(),
                origin_country: Some("US".into()),
                original_network: Some("HBO".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["sky_tv".into(), "now_tv".into()],
                season_gb_providers,
                enabled_subscriptions: subs(&["sky_tv", "now_tv"]),
                episodes: vec![
                    ep(3, 8, "S3E8", Some("2025-08-10"), true),
                    ep(4, 1, "Ring the Bells", Some("2026-11-01"), false),
                ],
                ..Default::default()
            },
            "2026-12-01",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: true }
        );
        assert_eq!(avail.badge, AvailabilityBadge::AvailableNow);
        assert_eq!(
            avail.badge.display_label().as_deref(),
            Some("Available Now")
        );
        assert!(!avail.lacks_confirmed_uk_schedule);
    }

    #[test]
    fn swat_exiles_s1_resolves_tier_3_when_tmdb_gb_has_now_or_sky() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "292742".into(),
                origin_country: Some("US".into()),
                original_network: Some("STARZ".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["now_tv".into()],
                enabled_subscriptions: subs(&["now_tv"]),
                episodes: vec![ep(1, 1, "Clean Entry", Some("2026-09-25"), false)],
                ..Default::default()
            },
            "2026-12-01",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: false }
        );
        assert_eq!(avail.badge, AvailabilityBadge::AvailableNow);
        assert!(!avail.lacks_confirmed_uk_schedule);
    }

    #[test]
    fn dig_290826_falls_back_to_tier_4_origin_date_without_blocking_tracking() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "290826".into(),
                origin_country: Some("US".into()),
                original_network: Some("Peacock".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec![],
                enabled_subscriptions: subs(&["sky_tv"]),
                episodes: vec![ep(1, 1, "Pilot", Some("2026-11-23"), false)],
                ..Default::default()
            },
            "2026-12-01",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AwaitingUkDate { in_progress: false }
        );
        assert_eq!(
            avail.badge,
            AvailabilityBadge::OriginDateFallback {
                origin_country: "US".into(),
                air_date: "2026-11-23".into(),
                has_aired: true,
            }
        );
        assert_eq!(
            avail.badge.display_label().as_deref(),
            Some("US Aired: 2026-11-23 • UK Date TBA")
        );
        assert!(avail.lacks_confirmed_uk_schedule);
        assert_eq!(
            avail.episode_status.get(&(1, 1)),
            Some(&RegionalDate::OriginDateOnly {
                origin_country: "US".into(),
                date: "2026-11-23".into(),
            })
        );
    }

    #[test]
    fn murdoch_mysteries_s20_ignores_unnumbered_alibi_reruns_and_keeps_s20_unconfirmed() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "12786".into(),
                show_title: Some("Murdoch Mysteries".into()),
                origin_country: Some("CA".into()),
                original_network: Some("CBC Television".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["sky_tv".into(), "now_tv".into()],
                enabled_subscriptions: subs(&["sky_tv"]),
                episodes: vec![
                    ep_with_overview(
                        19,
                        1,
                        "The Great Detective",
                        Some("2025-10-06"),
                        "Murdoch solves a crime at the Toronto railway station.",
                        true,
                    ),
                    ep_with_overview(
                        20,
                        1,
                        "Future Case",
                        Some("2026-10-05"),
                        "Murdoch investigates a mysterious disappearance at a Toronto university robotics exhibition.",
                        false,
                    ),
                ],
                uk_schedule: vec![],
                uk_epg: vec![EpgFact {
                    channel_name: "U&Alibi".into(),
                    provider_id: "sky_tv".into(),
                    season_number: None,
                    episode_number: None,
                    sub_title: None,
                    description: Some(
                        "After Ogden is sentenced to three years in prison for the death of an alderman's wife, Murdoch pursues the cocky politician with a vengeance."
                            .into(),
                    ),
                    uk_air_date: "2026-12-01".into(),
                    uk_air_time: "08:00".into(),
                    is_enabled: true,
                }],
                ..Default::default()
            },
            "2026-12-01",
        );

        assert_eq!(
            avail.episode_status.get(&(20, 1)),
            Some(&RegionalDate::OriginDateOnly {
                origin_country: "CA".into(),
                date: "2026-10-05".into(),
            })
        );
        assert!(avail.lacks_confirmed_uk_schedule);
        assert!(avail.is_caught_up);
        assert!(avail.next_uk_release.is_none());
    }

    #[test]
    fn swat_exiles_unnumbered_open_epg_synopsis_matches_s1e5_and_confirms_earlier_s1_episodes() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "292742".into(),
                show_title: Some("S.W.A.T. Exiles".into()),
                origin_country: Some("US".into()),
                original_network: Some("STARZ".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec![],
                enabled_subscriptions: subs(&["sky_tv"]),
                episodes: vec![
                    ep_with_overview(
                        1,
                        1,
                        "Clean Entry",
                        Some("2026-09-25"),
                        "Hondo Harrelson gets one shot at redemption: build an S.W.A.T. unit from LA's overlooked talent.",
                        false,
                    ),
                    ep_with_overview(
                        1,
                        4,
                        "Get Clear",
                        Some("2026-10-16"),
                        "Called to account for a mission gone sideways, Hondo and the Exiles relive a fatal ambush.",
                        false,
                    ),
                    ep_with_overview(
                        1,
                        5,
                        "Molotov Cocktail Attire",
                        Some("2026-10-23"),
                        "When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack.",
                        false,
                    ),
                    ep_with_overview(
                        1,
                        6,
                        "Hate Crime",
                        Some("2026-10-30"),
                        "When the FBI comes calling, Jude is pulled back undercover to infiltrate a white supremacist cell.",
                        false,
                    ),
                ],
                uk_schedule: vec![],
                uk_epg: vec![EpgFact {
                    channel_name: "Sky One".into(),
                    provider_id: "sky_tv".into(),
                    season_number: None,
                    episode_number: None,
                    sub_title: None,
                    description: Some(
                        "When a foreign dignitary is targeted in a hit hidden inside a protest scheme, the Exiles race to stop a deadly gala attack."
                            .into(),
                    ),
                    uk_air_date: "2026-12-02".into(),
                    uk_air_time: "23:00".into(),
                    is_enabled: true,
                }],
                ..Default::default()
            },
            "2026-12-01",
        );

        assert!(matches!(
            avail.episode_status.get(&(1, 5)),
            Some(RegionalDate::Confirmed {
                source: DateSource::UkEpg,
                network_or_provider: Some(ref ch),
                ..
            }) if ch == "Sky One"
        ));
        assert!(matches!(
            avail.episode_status.get(&(1, 1)),
            Some(RegionalDate::Confirmed {
                source: DateSource::BackCatalogue,
                network_or_provider: Some(ref ch),
                ..
            }) if ch == "Sky One"
        ));
        assert!(matches!(
            avail.episode_status.get(&(1, 4)),
            Some(RegionalDate::Confirmed {
                source: DateSource::BackCatalogue,
                network_or_provider: Some(ref ch),
                ..
            }) if ch == "Sky One"
        ));
        assert!(matches!(
            avail.episode_status.get(&(1, 6)),
            Some(RegionalDate::OriginDateOnly { .. })
        ));

        let next_uk = avail
            .next_uk_release
            .expect("S1E5 should be next UK release");
        assert_eq!(next_uk.season_number, 1);
        assert_eq!(next_uk.episode_number, 5);
        assert_eq!(next_uk.network_name.as_deref(), Some("Sky One"));
    }

    #[test]
    fn harry_potter_224377_hbo_resolves_day_and_date_on_hbo_max_when_subscribed() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "224377".into(),
                show_title: Some("Harry Potter".into()),
                origin_country: Some("US".into()),
                original_network: Some("HBO".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec![],
                enabled_subscriptions: subs(&["hbo_max"]),
                episodes: vec![ep(1, 1, "Episode 1", Some("2026-12-25"), false)],
                ..Default::default()
            },
            "2026-12-20",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AiringSoon {
                date: "2026-12-25".into()
            }
        );
        assert_eq!(avail.badge, AvailabilityBadge::Drops("2026-12-25".into()));
        assert_eq!(avail.watch_on, vec!["HBO Max".to_string()]);
        assert!(!avail.lacks_confirmed_uk_schedule);
    }

    #[test]
    fn hulu_originals_resolve_day_and_date_on_disney_plus_uk_when_subscribed() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "262788".into(),
                show_title: Some("The Spot".into()),
                origin_country: Some("US".into()),
                original_network: Some("Hulu".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec![],
                enabled_subscriptions: subs(&["disney_plus_uk"]),
                episodes: vec![ep(1, 1, "Episode 1", Some("2027-01-13"), false)],
                ..Default::default()
            },
            "2026-12-20",
        );

        assert_eq!(
            avail.category,
            WatchCategory::AiringSoon {
                date: "2027-01-13".into()
            }
        );
        assert_eq!(avail.badge, AvailabilityBadge::Drops("2027-01-13".into()));
        assert_eq!(avail.watch_on, vec!["Disney+ UK".to_string()]);
        assert!(!avail.lacks_confirmed_uk_schedule);
    }

    #[test]
    fn maigret_s2_resolves_tier_3_on_uktv_play_only_when_season_confirmed_and_enabled() {
        let mut season_gb_providers = HashMap::new();
        season_gb_providers.insert(2, vec!["uktv_play".into()]);

        let base_input = ShowAvailabilityInput {
            show_id: "271051".into(),
            show_title: Some("Maigret".into()),
            origin_country: Some("US".into()),
            original_network: Some("PBS".into()),
            status: Some("Returning Series".into()),
            gb_providers: vec!["uktv_play".into()],
            season_gb_providers,
            enabled_subscriptions: subs(&["uktv_play"]),
            episodes: vec![
                ep(1, 1, "S1E1", Some("2025-10-05"), true),
                ep(2, 1, "\"The Hanged Man\" (1)", Some("2026-10-18"), false),
                ep(2, 2, "\"The Hanged Man\" (2)", Some("2026-10-25"), false),
            ],
            ..Default::default()
        };

        let avail = ShowAvailabilityResolver::resolve(&base_input, "2026-12-22");
        assert_eq!(
            avail.episode_status.get(&(2, 1)),
            Some(&RegionalDate::Confirmed {
                date: "2026-10-18".into(),
                air_time: None,
                network_or_provider: Some("UKTV Play".into()),
                source: DateSource::UkStreamingProvider,
            })
        );
        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: true }
        );
        assert!(!avail.lacks_confirmed_uk_schedule);

        // If uktv_play is not enabled, S2 resolves to NotOnYourServices
        let mut disabled_input = base_input.clone();
        disabled_input.enabled_subscriptions = subs(&["sky_tv"]);
        let disabled_avail = ShowAvailabilityResolver::resolve(&disabled_input, "2026-12-22");
        assert_eq!(
            disabled_avail.episode_status.get(&(2, 1)),
            Some(&RegionalDate::NotOnYourServices)
        );

        // If S2 episode has not aired yet (tmdb_date > uk_today), it stays OriginDateOnly
        let future_avail = ShowAvailabilityResolver::resolve(&base_input, "2026-10-01");
        assert_eq!(
            future_avail.episode_status.get(&(2, 1)),
            Some(&RegionalDate::OriginDateOnly {
                origin_country: "US".into(),
                date: "2026-10-18".into(),
            })
        );
    }

    #[test]
    fn traitors_us_s5_resolves_tier_3_on_bbc_iplayer_when_season_confirmed() {
        let mut season_gb_providers = HashMap::new();
        season_gb_providers.insert(5, vec!["bbc_iplayer".into()]);

        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "215943".into(),
                show_title: Some("The Traitors".into()),
                origin_country: Some("US".into()),
                original_network: Some("NBC".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["bbc_iplayer".into()],
                season_gb_providers,
                enabled_subscriptions: subs(&["bbc_iplayer"]),
                episodes: vec![
                    ep(4, 1, "S4E1", Some("2025-12-01"), true),
                    ep(5, 1, "S5E1", Some("2026-09-17"), false),
                ],
                ..Default::default()
            },
            "2026-12-22",
        );

        assert_eq!(
            avail.episode_status.get(&(5, 1)),
            Some(&RegionalDate::Confirmed {
                date: "2026-09-17".into(),
                air_time: None,
                network_or_provider: Some("BBC iPlayer".into()),
                source: DateSource::UkStreamingProvider,
            })
        );
        assert_eq!(
            avail.category,
            WatchCategory::AvailableNow { in_progress: true }
        );
    }

    #[test]
    fn open_epg_description_title_prefix_matches_episode_without_overview_overlap() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "271051".into(),
                show_title: Some("Maigret".into()),
                origin_country: Some("US".into()),
                original_network: Some("PBS".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["uktv_play".into()],
                enabled_subscriptions: subs(&["uktv_play"]),
                episodes: vec![
                    ep(1, 5, "Maigret Comes Home (1)", Some("2025-11-02"), false),
                    ep(1, 6, "Maigret Comes Home (2)", Some("2025-11-09"), false),
                    ep(2, 1, "\"The Hanged Man\" (1)", Some("2026-10-18"), false),
                ],
                uk_epg: vec![EpgFact {
                    channel_name: "U&Drama".into(),
                    provider_id: "uktv_play".into(),
                    season_number: None,
                    episode_number: None,
                    sub_title: None,
                    description: Some(
                        "The Hanged Man: Part 1: Completely rewritten synopsis for UK TV listings."
                            .into(),
                    ),
                    uk_air_date: "2026-12-22".into(),
                    uk_air_time: "20:00".into(),
                    is_enabled: true,
                }],
                ..Default::default()
            },
            "2026-12-22",
        );

        assert_eq!(
            avail.episode_status.get(&(2, 1)),
            Some(&RegionalDate::Confirmed {
                date: "2026-12-22".into(),
                air_time: Some("20:00".into()),
                network_or_provider: Some("U&Drama".into()),
                source: DateSource::UkEpg,
            })
        );
    }

    #[test]
    fn from_124364_mgm_plus_with_netflix_back_catalogue_does_not_claim_day_and_date() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "124364".into(),
                show_title: Some("FROM".into()),
                origin_country: Some("US".into()),
                original_network: Some("MGM+".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["netflix_uk".into(), "sky_tv".into()],
                enabled_subscriptions: subs(&["netflix_uk", "sky_tv"]),
                episodes: vec![
                    ep(
                        1,
                        1,
                        "Long Day's Journey Into Night",
                        Some("2022-02-20"),
                        true,
                    ),
                    ep(4, 1, "Season 4 Premiere", Some("2027-03-01"), false),
                ],
                ..Default::default()
            },
            "2026-12-22",
        );

        assert_eq!(
            avail.episode_status.get(&(4, 1)),
            Some(&RegionalDate::OriginDateOnly {
                origin_country: "US".into(),
                date: "2027-03-01".into(),
            })
        );
        assert!(avail.lacks_confirmed_uk_schedule);
    }

    #[test]
    fn memory_of_a_killer_291339_fox_with_prime_video_does_not_claim_day_and_date() {
        let avail = ShowAvailabilityResolver::resolve(
            &ShowAvailabilityInput {
                show_id: "291339".into(),
                show_title: Some("Memory of a Killer".into()),
                origin_country: Some("US".into()),
                original_network: Some("FOX".into()),
                status: Some("Returning Series".into()),
                gb_providers: vec!["prime_video_uk".into()],
                enabled_subscriptions: subs(&["prime_video_uk"]),
                episodes: vec![ep(1, 1, "Pilot", Some("2027-02-01"), false)],
                ..Default::default()
            },
            "2026-12-22",
        );

        assert_eq!(
            avail.episode_status.get(&(1, 1)),
            Some(&RegionalDate::OriginDateOnly {
                origin_country: "US".into(),
                date: "2027-02-01".into(),
            })
        );
        assert!(avail.lacks_confirmed_uk_schedule);
    }
}
