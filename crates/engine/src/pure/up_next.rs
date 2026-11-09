use std::collections::HashSet;

use shared::models::{EpisodeRecord, ShowProgress, UpNextEpisode, WatchedEpisode};

/// Pure side-effect-free calculation engine for episode watch progress and next unwatched episode.
pub struct UpNextEngine;

impl UpNextEngine {
    /// Computes the overall `ShowProgress` for a series given all known episodes and watched records.
    ///
    /// Identifies the lowest unwatched episode ordered by `(season_number ASC, episode_number ASC)`.
    /// When all episodes are watched, `is_completed = true` and `up_next = None`.
    pub fn calculate_progress(
        episodes: &[EpisodeRecord],
        watched: &[WatchedEpisode],
    ) -> ShowProgress {
        let watched_set: HashSet<(u32, u32)> = watched
            .iter()
            .map(|w| (w.season_number, w.episode_number))
            .collect();

        Self::calculate_progress_from_set(episodes, &watched_set)
    }

    /// Computes progress using a set of `(season_number, episode_number)` watched tuples.
    pub fn calculate_progress_from_set(
        episodes: &[EpisodeRecord],
        watched_set: &HashSet<(u32, u32)>,
    ) -> ShowProgress {
        let total_episodes = episodes.len() as u32;

        let watched_episodes = episodes
            .iter()
            .filter(|ep| watched_set.contains(&(ep.season_number, ep.episode_number)))
            .count() as u32;

        let percentage = if total_episodes > 0 {
            (watched_episodes as f32 / total_episodes as f32) * 100.0
        } else {
            0.0
        };

        let is_completed = total_episodes > 0 && watched_episodes >= total_episodes;

        let up_next = Self::compute_up_next_from_set(episodes, watched_set);

        ShowProgress {
            total_episodes,
            watched_episodes,
            percentage,
            up_next,
            is_completed,
        }
    }

    /// Identifies the next unwatched episode from a list of episodes and watched records.
    pub fn compute_up_next(
        episodes: &[EpisodeRecord],
        watched: &[WatchedEpisode],
    ) -> Option<UpNextEpisode> {
        let watched_set: HashSet<(u32, u32)> = watched
            .iter()
            .map(|w| (w.season_number, w.episode_number))
            .collect();

        Self::compute_up_next_from_set(episodes, &watched_set)
    }

    /// Identifies the next unwatched episode using a set of watched episode tuples.
    pub fn compute_up_next_from_set(
        episodes: &[EpisodeRecord],
        watched_set: &HashSet<(u32, u32)>,
    ) -> Option<UpNextEpisode> {
        let mut sorted_episodes: Vec<&EpisodeRecord> = episodes.iter().collect();
        sorted_episodes.sort_by_key(|e| (e.season_number, e.episode_number));

        sorted_episodes
            .into_iter()
            .find(|ep| !watched_set.contains(&(ep.season_number, ep.episode_number)))
            .map(|ep| UpNextEpisode {
                season_number: ep.season_number,
                episode_number: ep.episode_number,
                title: ep.name.clone(),
                air_date: ep.air_date.clone(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_progress_correctly_when_some_watched() {
        let episodes = vec![
            EpisodeRecord {
                show_id: "s1".into(),
                season_number: 1,
                episode_number: 1,
                name: "Ep 1".into(),
                air_date: Some("2026-01-01".into()),
                overview: None,
                still_path: None,
                runtime: None,
            },
            EpisodeRecord {
                show_id: "s1".into(),
                season_number: 1,
                episode_number: 2,
                name: "Ep 2".into(),
                air_date: Some("2026-01-08".into()),
                overview: None,
                still_path: None,
                runtime: None,
            },
        ];
        let watched = vec![WatchedEpisode {
            season_number: 1,
            episode_number: 1,
            watched_at: 12345,
        }];

        let progress = UpNextEngine::calculate_progress(&episodes, &watched);
        assert_eq!(progress.total_episodes, 2);
        assert_eq!(progress.watched_episodes, 1);
        assert_eq!(progress.percentage, 50.0);
        assert!(!progress.is_completed);
        assert_eq!(
            progress.up_next,
            Some(UpNextEpisode {
                season_number: 1,
                episode_number: 2,
                title: "Ep 2".into(),
                air_date: Some("2026-01-08".into()),
            })
        );
    }
}
