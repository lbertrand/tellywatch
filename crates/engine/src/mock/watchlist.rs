use async_trait::async_trait;
use shared::models::EngineError;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

/// In-memory mock implementation of `WatchlistStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockWatchlistStore {
    pub watchlist: Arc<RwLock<HashSet<String>>>,
    pub seasons: Arc<RwLock<HashMap<String, Vec<shared::models::SeasonSummary>>>>,
    pub episodes: Arc<RwLock<HashMap<String, Vec<shared::models::EpisodeRecord>>>>,
    pub watched: Arc<RwLock<HashSet<(String, u32, u32)>>>,
}

impl MockWatchlistStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seeds seasons and episodes into the in-memory mock store for tests.
    pub async fn seed_seasons_and_episodes(
        &self,
        show_id: &str,
        seasons: &[shared::models::SeasonSummary],
        episodes: &[shared::models::EpisodeRecord],
    ) {
        self.seasons
            .write()
            .await
            .insert(show_id.to_string(), seasons.to_vec());
        self.episodes
            .write()
            .await
            .insert(show_id.to_string(), episodes.to_vec());
    }
}

#[async_trait]
impl crate::traits::WatchlistStore for MockWatchlistStore {
    async fn get_watchlist(&self) -> Result<Vec<shared::models::WatchlistEntry>, EngineError> {
        let watchlist_guard = self.watchlist.read().await;
        let show_ids: Vec<String> = watchlist_guard.iter().cloned().collect();
        drop(watchlist_guard);
        let mut avail_map =
            crate::traits::ShowAvailabilityStore::get_show_availability_batch(self, &show_ids)
                .await?;
        let mut entries = Vec::with_capacity(show_ids.len());
        for show_id in show_ids {
            let availability = avail_map.remove(&show_id);
            let progress = availability
                .as_ref()
                .map(|a| a.progress.clone())
                .unwrap_or_default();
            entries.push(shared::models::WatchlistEntry {
                show_id: show_id.clone(),
                title: show_id,
                poster_url: None,
                provider_ids: vec![],
                progress,
                in_watchlist: true,
                status: None,
                availability,
            });
        }
        Ok(entries)
    }

    async fn add_to_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let mut watchlist_guard = self.watchlist.write().await;
        watchlist_guard.insert(show_id.to_string());
        Ok(())
    }

    async fn remove_from_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let mut watchlist_guard = self.watchlist.write().await;
        watchlist_guard.remove(show_id);
        Ok(())
    }

    async fn is_in_watchlist(&self, show_id: &str) -> Result<bool, EngineError> {
        let watchlist_guard = self.watchlist.read().await;
        Ok(watchlist_guard.contains(show_id))
    }

    async fn get_show_progress(
        &self,
        show_id: &str,
    ) -> Result<Option<shared::models::ShowProgress>, EngineError> {
        let episodes_guard = self.episodes.read().await;
        let show_episodes = episodes_guard.get(show_id).cloned().unwrap_or_default();

        let watched_guard = self.watched.read().await;
        let watched_episodes: Vec<shared::models::WatchedEpisode> = watched_guard
            .iter()
            .filter(|(s, _, _)| s == show_id)
            .map(|(_, season, episode)| shared::models::WatchedEpisode {
                season_number: *season,
                episode_number: *episode,
                watched_at: 0,
            })
            .collect();

        let progress =
            crate::pure::UpNextEngine::calculate_progress(&show_episodes, &watched_episodes);
        Ok(Some(progress))
    }

    async fn set_episode_watched(
        &self,
        show_id: &str,
        season_number: u32,
        episode_number: u32,
        is_watched: bool,
    ) -> Result<(), EngineError> {
        let mut watched_guard = self.watched.write().await;
        let key = (show_id.to_string(), season_number, episode_number);
        if is_watched {
            watched_guard.insert(key);
        } else {
            watched_guard.remove(&key);
        }
        Ok(())
    }

    async fn set_season_watched(
        &self,
        show_id: &str,
        season_number: u32,
        is_watched: bool,
    ) -> Result<(), EngineError> {
        let episodes_guard = self.episodes.read().await;
        let mut watched_guard = self.watched.write().await;
        if let Some(show_episodes) = episodes_guard.get(show_id) {
            for ep in show_episodes
                .iter()
                .filter(|e| e.season_number == season_number)
            {
                let key = (show_id.to_string(), ep.season_number, ep.episode_number);
                if is_watched {
                    watched_guard.insert(key);
                } else {
                    watched_guard.remove(&key);
                }
            }
        }
        Ok(())
    }

    async fn set_series_watched(&self, show_id: &str, is_watched: bool) -> Result<(), EngineError> {
        let episodes_guard = self.episodes.read().await;
        let mut watched_guard = self.watched.write().await;
        if let Some(show_episodes) = episodes_guard.get(show_id) {
            for ep in show_episodes.iter() {
                let key = (show_id.to_string(), ep.season_number, ep.episode_number);
                if is_watched {
                    watched_guard.insert(key);
                } else {
                    watched_guard.remove(&key);
                }
            }
        }
        Ok(())
    }

    async fn reset_show_progress(&self, show_id: &str) -> Result<(), EngineError> {
        let mut watched_guard = self.watched.write().await;
        watched_guard.retain(|(s, _, _)| s != show_id);
        Ok(())
    }

    async fn get_show_seasons(
        &self,
        show_id: &str,
    ) -> Result<Vec<shared::models::SeasonDetail>, EngineError> {
        let seasons_guard = self.seasons.read().await;
        let episodes_guard = self.episodes.read().await;
        let watched_guard = self.watched.read().await;

        let seasons = seasons_guard.get(show_id).cloned().unwrap_or_default();
        let episodes = episodes_guard.get(show_id).cloned().unwrap_or_default();

        let watched_set: HashSet<(u32, u32)> = watched_guard
            .iter()
            .filter(|(s, _, _)| s == show_id)
            .map(|(_, season, episode)| (*season, *episode))
            .collect();

        let mut seasons_map: std::collections::BTreeMap<
            u32,
            (String, u32, Vec<shared::models::EpisodeDetail>),
        > = std::collections::BTreeMap::new();

        for s in seasons {
            seasons_map.insert(s.season_number, (s.name, s.episode_count, Vec::new()));
        }

        for ep in episodes {
            let watched = watched_set.contains(&(ep.season_number, ep.episode_number));
            let entry = seasons_map
                .entry(ep.season_number)
                .or_insert_with(|| (format!("Season {}", ep.season_number), 0, Vec::new()));
            entry.2.push(shared::models::EpisodeDetail {
                season_number: ep.season_number,
                episode_number: ep.episode_number,
                name: ep.name,
                air_date: ep.air_date,
                overview: ep.overview,
                watched,
                still_path: ep.still_path,
                runtime: ep.runtime,
                regional_date: None,
            });
        }

        let result = seasons_map
            .into_iter()
            .map(|(s_num, (name, ep_count, eps))| {
                let actual_count = if ep_count == 0 {
                    eps.len() as u32
                } else {
                    ep_count
                };
                shared::models::SeasonDetail {
                    season_number: s_num,
                    episode_count: actual_count,
                    name,
                    episodes: eps,
                }
            })
            .collect();

        Ok(result)
    }
}

#[async_trait]
impl crate::traits::ShowAvailabilityStore for MockWatchlistStore {
    async fn get_show_availability(
        &self,
        show_id: &str,
    ) -> Result<shared::models::ShowAvailability, EngineError> {
        let episodes_guard = self.episodes.read().await;
        let watched_guard = self.watched.read().await;
        let eps = episodes_guard.get(show_id).cloned().unwrap_or_default();
        let facts: Vec<crate::pure::EpisodeFact> = eps
            .into_iter()
            .filter(|e| e.season_number > 0)
            .map(|e| crate::pure::EpisodeFact {
                watched: watched_guard.contains(&(
                    show_id.to_string(),
                    e.season_number,
                    e.episode_number,
                )),
                season_number: e.season_number,
                episode_number: e.episode_number,
                name: e.name,
                air_date: e.air_date,
                overview: e.overview,
            })
            .collect();

        Ok(crate::pure::ShowAvailabilityResolver::resolve(
            &crate::pure::ShowAvailabilityInput {
                show_id: show_id.to_string(),
                episodes: facts,
                ..Default::default()
            },
            &crate::pure::uk_today_date_string(),
        ))
    }

    async fn get_show_availability_batch(
        &self,
        show_ids: &[String],
    ) -> Result<HashMap<String, shared::models::ShowAvailability>, EngineError> {
        let mut out = HashMap::new();
        for id in show_ids {
            out.insert(id.clone(), self.get_show_availability(id).await?);
        }
        Ok(out)
    }
}
