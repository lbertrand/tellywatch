use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::details::NextEpisodeAirInfo;
use super::watchlist::ShowProgress;

/// Source of truth that establishes a UK regional air/release date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateSource {
    /// Confirmed from TVMaze UK broadcast/streaming schedule_items.
    UkSchedule,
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
    UkDateUnconfirmed,
    NotOnYourServices,
    CaughtUp,
    Ended,
    #[default]
    None,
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
    #[serde(default, with = "episode_status_serde")]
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
}
