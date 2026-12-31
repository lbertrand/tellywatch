use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::details::NextEpisodeAirInfo;
use super::watchlist::ShowProgress;

/// Source of truth that establishes a UK regional air/release date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateSource {
    /// Confirmed from TVMaze UK broadcast/streaming schedule_items.
    UkSchedule,
    /// Confirmed from local cached UK XMLTV linear EPG (e.g. Sky One).
    UkEpg,
    /// Active UK OTT/simulcast availability from TMDB `results.GB` watch providers (e.g. NOW / Sky Go).
    UkStreamingProvider,
    /// Domestic UK commission/broadcaster (GB origin or UK domestic network).
    UkDomestic,
    /// Global simultaneous SVOD platform on an enabled subscription.
    DayAndDateSvod,
    /// Prior season (or ended series) streaming in the back-catalogue of an enabled UK provider.
    BackCatalogue,
}

/// Regional UK release date state for a single episode.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionalDate {
    /// Confirmed UK release date on an enabled subscription.
    Confirmed {
        date: String,
        air_time: Option<String>,
        network_or_provider: Option<String>,
        source: DateSource,
    },
    /// Canonical origin-country air date preserved when UK linear/OTT date is TBA.
    OriginDateOnly {
        origin_country: String,
        date: String,
    },
    /// Aired or scheduled in origin country, but no confirmed UK air date yet.
    #[default]
    Unconfirmed,
    /// Scheduled or streaming in the UK, but only on providers the user has not enabled.
    NotOnYourServices,
    /// Placeholder episode on TMDB with no air date anywhere (`air_date IS NULL`).
    Tba,
}

/// Regional availability details for the next episode to watch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeAvailability {
    pub season_number: u32,
    pub episode_number: u32,
    pub title: String,
    pub regional_date: RegionalDate,
}

/// Unified watchlist priority category derived from episode availability and progress.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchCategory {
    /// Next unwatched episode has `RegionalDate::Confirmed` with `date <= uk_today`.
    AvailableNow { in_progress: bool },
    /// Next unwatched episode has `RegionalDate::Confirmed` with `date > uk_today`.
    AiringSoon { date: String },
    /// Next unwatched episode has `RegionalDate::Unconfirmed` (or unstarted `Tba`).
    AwaitingUkDate { in_progress: bool },
    /// Show is only on disabled UK providers or has no UK provider for a foreign show.
    NotOnYourServices { in_progress: bool },
    /// Ongoing series where all UK-available episodes are watched (and no future date is confirmed yet).
    #[default]
    CaughtUp,
    /// Ended or Canceled series where all episodes are watched (moves to Archive).
    Completed,
}

/// Canonical status badge displayed on show cards and detail heroes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AvailabilityBadge {
    AvailableNow,
    Drops(String),
    LinearBroadcast {
        channel: String,
        air_date: String,
        air_time: String,
    },
    StreamingOnUk(String),
    OriginDateFallback {
        origin_country: String,
        air_date: String,
        has_aired: bool,
    },
    UkDateUnconfirmed,
    NotOnYourServices,
    CaughtUp,
    Ended,
    #[default]
    None,
}

/// Computes the 3-letter weekday abbreviation (`Mon`..`Sun`) for an ISO `YYYY-MM-DD` date
/// using Howard Hinnant's civil-days algorithm.
pub fn weekday_short_from_iso(date: &str) -> Option<&'static str> {
    let trimmed = date.trim();
    if trimmed.len() < 10 {
        return None;
    }
    let prefix = &trimmed[..10];
    let bytes = prefix.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i64 = prefix[..4].parse().ok()?;
    let m: u64 = prefix[5..7].parse().ok()?;
    let d: u64 = prefix[8..10].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_epoch = era * 146_097 + (doe as i64) - 719_468;
    let dow = (days_since_epoch + 4).rem_euclid(7);
    Some(match dow {
        0 => "Sun",
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        _ => "Sat",
    })
}

impl AvailabilityBadge {
    /// Formats a human-readable badge label for tiered UK availability states.
    pub fn display_label(&self) -> Option<String> {
        match self {
            Self::LinearBroadcast {
                channel,
                air_date,
                air_time,
            } => {
                let time = air_time.trim();
                match (weekday_short_from_iso(air_date), time.is_empty()) {
                    (Some(day), false) => Some(format!("{channel} • {day}, {time}")),
                    (Some(day), true) => Some(format!("{channel} • {day}")),
                    (None, false) => Some(format!("{channel} • {time}")),
                    (None, true) => Some(channel.clone()),
                }
            }
            Self::StreamingOnUk(label) => Some(format!("Streaming on {label}")),
            Self::OriginDateFallback {
                origin_country,
                air_date,
                has_aired,
            } => {
                if *has_aired {
                    Some(format!("{origin_country} Aired: {air_date} • UK Date TBA"))
                } else {
                    Some(format!("{origin_country} Airs: {air_date} • UK Date TBA"))
                }
            }
            Self::AvailableNow => Some("Available Now".to_string()),
            Self::Drops(date) => Some(format!("Drops {date}")),
            Self::UkDateUnconfirmed => Some("UK Date Unconfirmed".to_string()),
            Self::NotOnYourServices => Some("Not on your services".to_string()),
            Self::CaughtUp => Some("Caught Up".to_string()),
            Self::Ended => Some("Ended".to_string()),
            Self::None => None,
        }
    }
}

mod episode_status_serde {
    use std::collections::BTreeMap;

    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::RegionalDate;

    pub fn serialize<S>(
        map: &BTreeMap<(u32, u32), RegionalDate>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let string_map: BTreeMap<String, &RegionalDate> = map
            .iter()
            .map(|((season, episode), date)| (format!("{season}:{episode}"), date))
            .collect();
        string_map.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<(u32, u32), RegionalDate>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let string_map: BTreeMap<String, RegionalDate> = BTreeMap::deserialize(deserializer)?;
        let mut out = BTreeMap::new();
        for (key, value) in string_map {
            let (season_str, ep_str) = key
                .split_once(':')
                .ok_or_else(|| D::Error::custom(format!("invalid episode key: {key}")))?;
            let season = season_str
                .parse::<u32>()
                .map_err(|e| D::Error::custom(format!("invalid season in {key}: {e}")))?;
            let episode = ep_str
                .parse::<u32>()
                .map_err(|e| D::Error::custom(format!("invalid episode in {key}: {e}")))?;
            out.insert((season, episode), value);
        }
        Ok(out)
    }
}

/// Unified UK availability projection consumed by cards, watchlist categories, home rows, hero banner, and seasons.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShowAvailability {
    pub show_id: String,
    pub category: WatchCategory,
    pub badge: AvailabilityBadge,
    pub is_caught_up: bool,
    pub lacks_confirmed_uk_schedule: bool,
    pub next_to_watch: Option<EpisodeAvailability>,
    pub next_uk_release: Option<NextEpisodeAirInfo>,
    #[serde(default)]
    pub watch_on: Vec<String>,
    pub progress: ShowProgress,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        with = "episode_status_serde"
    )]
    pub episode_status: BTreeMap<(u32, u32), RegionalDate>,
}

impl ShowAvailability {
    /// Returns the resolved regional date for `(season_number, episode_number)` if present.
    pub fn regional_date_for(
        &self,
        season_number: u32,
        episode_number: u32,
    ) -> Option<&RegionalDate> {
        self.episode_status.get(&(season_number, episode_number))
    }

    /// Returns true if the show belongs in the Home "Up Next" row (started + episode ready to watch now).
    pub fn is_up_next_ready(&self) -> bool {
        matches!(
            self.category,
            WatchCategory::AvailableNow { in_progress: true }
        )
    }

    /// Returns sorted, distinct regular season numbers (`> 0`) from `next_to_watch`
    /// up to the latest regular season that contain at least one unconfirmed episode
    /// (`OriginDateOnly` or `Unconfirmed`). Returns empty when the show is `Completed`
    /// or has no `next_to_watch` episode.
    pub fn seasons_needing_uk_provider_check(&self) -> Vec<u32> {
        if matches!(self.category, WatchCategory::Completed) {
            return Vec::new();
        }
        let Some(start_season) = self
            .next_to_watch
            .as_ref()
            .map(|n| n.season_number)
            .filter(|&s| s > 0)
        else {
            return Vec::new();
        };
        let Some(&max_season) = self
            .episode_status
            .keys()
            .map(|(s, _)| s)
            .filter(|&&s| s > 0)
            .max()
        else {
            return Vec::new();
        };
        if start_season > max_season {
            return Vec::new();
        }
        let mut seasons = std::collections::BTreeSet::new();
        for (&(season, _), status) in &self.episode_status {
            if season >= start_season
                && season <= max_season
                && matches!(
                    status,
                    RegionalDate::OriginDateOnly { .. } | RegionalDate::Unconfirmed
                )
            {
                seasons.insert(season);
            }
        }
        seasons.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_availability_serde_roundtrip_handles_tuple_map_keys() {
        let mut episode_status = BTreeMap::new();
        episode_status.insert(
            (3, 1),
            RegionalDate::Confirmed {
                date: "2027-01-05".into(),
                air_time: None,
                network_or_provider: Some("Disney+ UK".into()),
                source: DateSource::DayAndDateSvod,
            },
        );
        episode_status.insert((4, 1), RegionalDate::Tba);

        let avail = ShowAvailability {
            show_id: "226637".into(),
            category: WatchCategory::AiringSoon {
                date: "2027-01-05".into(),
            },
            badge: AvailabilityBadge::Drops("2027-01-05".into()),
            is_caught_up: true,
            lacks_confirmed_uk_schedule: false,
            next_to_watch: Some(EpisodeAvailability {
                season_number: 3,
                episode_number: 1,
                title: "Garage Band".into(),
                regional_date: episode_status.get(&(3, 1)).cloned().unwrap(),
            }),
            next_uk_release: Some(NextEpisodeAirInfo {
                season_number: 3,
                episode_number: 1,
                name: "Garage Band".into(),
                air_date: "2027-01-05".into(),
                air_time: None,
                network_name: Some("Disney+ UK".into()),
            }),
            watch_on: vec!["Disney+ UK".into()],
            progress: ShowProgress {
                total_episodes: 28,
                watched_episodes: 28,
                percentage: 100.0,
                up_next: None,
                is_completed: false,
            },
            episode_status,
        };

        let json = serde_json::to_string(&avail).expect("serialize ShowAvailability");
        let parsed: ShowAvailability =
            serde_json::from_str(&json).expect("deserialize ShowAvailability");
        assert_eq!(parsed, avail);
    }

    #[test]
    fn tiered_uk_availability_badges_and_serde_roundtrip() {
        let linear = AvailabilityBadge::LinearBroadcast {
            channel: "Sky One".into(),
            air_date: "2026-12-03".into(), // Thursday
            air_time: "21:00".into(),
        };
        assert_eq!(
            linear.display_label().as_deref(),
            Some("Sky One • Thu, 21:00")
        );

        let streaming = AvailabilityBadge::StreamingOnUk("NOW / Sky".into());
        assert_eq!(
            streaming.display_label().as_deref(),
            Some("Streaming on NOW / Sky")
        );

        let aired_origin = AvailabilityBadge::OriginDateFallback {
            origin_country: "US".into(),
            air_date: "2026-10-05".into(),
            has_aired: true,
        };
        assert_eq!(
            aired_origin.display_label().as_deref(),
            Some("US Aired: 2026-10-05 • UK Date TBA")
        );

        let future_origin = AvailabilityBadge::OriginDateFallback {
            origin_country: "US".into(),
            air_date: "2027-03-15".into(),
            has_aired: false,
        };
        assert_eq!(
            future_origin.display_label().as_deref(),
            Some("US Airs: 2027-03-15 • UK Date TBA")
        );

        let rd_origin = RegionalDate::OriginDateOnly {
            origin_country: "US".into(),
            date: "2026-10-05".into(),
        };
        let json = serde_json::to_string(&rd_origin).unwrap();
        let back: RegionalDate = serde_json::from_str(&json).unwrap();
        assert_eq!(back, rd_origin);

        for src in [DateSource::UkEpg, DateSource::UkStreamingProvider] {
            let s = serde_json::to_string(&src).unwrap();
            let b: DateSource = serde_json::from_str(&s).unwrap();
            assert_eq!(b, src);
        }
    }

    #[test]
    fn seasons_needing_uk_provider_check_covers_next_to_watch_through_current() {
        let mut episode_status = BTreeMap::new();
        episode_status.insert(
            (1, 1),
            RegionalDate::Confirmed {
                date: "2025-10-05".into(),
                air_time: None,
                network_or_provider: Some("UKTV Play".into()),
                source: DateSource::BackCatalogue,
            },
        );
        episode_status.insert(
            (2, 1),
            RegionalDate::OriginDateOnly {
                origin_country: "US".into(),
                date: "2026-10-18".into(),
            },
        );
        let maigret_avail = ShowAvailability {
            show_id: "271051".into(),
            next_to_watch: Some(EpisodeAvailability {
                season_number: 1,
                episode_number: 1,
                title: "Ep 1".into(),
                regional_date: episode_status.get(&(1, 1)).cloned().unwrap(),
            }),
            episode_status,
            ..Default::default()
        };
        assert_eq!(maigret_avail.seasons_needing_uk_provider_check(), vec![2]);

        let mut multi_status = BTreeMap::new();
        for s in 1..=4 {
            multi_status.insert(
                (s, 1),
                RegionalDate::OriginDateOnly {
                    origin_country: "US".into(),
                    date: format!("202{s}-01-01"),
                },
            );
        }
        let multi_avail = ShowAvailability {
            show_id: "999".into(),
            next_to_watch: Some(EpisodeAvailability {
                season_number: 2,
                episode_number: 1,
                title: "S2E1".into(),
                regional_date: multi_status.get(&(2, 1)).cloned().unwrap(),
            }),
            episode_status: multi_status,
            ..Default::default()
        };
        assert_eq!(
            multi_avail.seasons_needing_uk_provider_check(),
            vec![2, 3, 4]
        );

        let mut confirmed_or_tba = BTreeMap::new();
        confirmed_or_tba.insert(
            (1, 1),
            RegionalDate::Confirmed {
                date: "2026-01-01".into(),
                air_time: None,
                network_or_provider: Some("BBC iPlayer".into()),
                source: DateSource::UkDomestic,
            },
        );
        confirmed_or_tba.insert((2, 1), RegionalDate::Tba);
        let none_needed = ShowAvailability {
            show_id: "1000".into(),
            episode_status: confirmed_or_tba,
            ..Default::default()
        };
        assert!(none_needed.seasons_needing_uk_provider_check().is_empty());

        let mut completed_status = BTreeMap::new();
        for s in 1..=4 {
            completed_status.insert(
                (s, 1),
                RegionalDate::OriginDateOnly {
                    origin_country: "US".into(),
                    date: format!("201{s}-01-01"),
                },
            );
        }
        let completed_avail = ShowAvailability {
            show_id: "60802".into(),
            category: WatchCategory::Completed,
            next_to_watch: None,
            episode_status: completed_status,
            ..Default::default()
        };
        assert!(completed_avail
            .seasons_needing_uk_provider_check()
            .is_empty());
    }

    #[test]
    fn show_availability_skips_empty_episode_status_and_roundtrips() {
        let avail = ShowAvailability {
            show_id: "42".into(),
            category: WatchCategory::AvailableNow { in_progress: true },
            badge: AvailabilityBadge::AvailableNow,
            watch_on: vec!["BBC iPlayer".into()],
            ..Default::default()
        };
        let json = serde_json::to_string(&avail).expect("serialize ShowAvailability");
        assert!(
            !json.contains("episode_status"),
            "Empty episode_status should be omitted from JSON: {json}"
        );
        let parsed: ShowAvailability = serde_json::from_str(&json)
            .expect("deserialize ShowAvailability without episode_status");
        assert_eq!(parsed, avail);
    }
}
