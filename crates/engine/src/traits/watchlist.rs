use async_trait::async_trait;
use shared::models::EngineError;

/// Watchlist persistence and progress tracking interface.
#[async_trait]
pub trait WatchlistStore: Send + Sync {
    /// Retrieves all watchlist entries with progress details.
    async fn get_watchlist(&self) -> Result<Vec<shared::models::WatchlistEntry>, EngineError>;

    /// Retrieves all show IDs currently in the watchlist.
    async fn get_watchlist_show_ids(&self) -> Result<Vec<String>, EngineError> {
        let entries = self.get_watchlist().await?;
        Ok(entries.into_iter().map(|e| e.show_id).collect())
    }

    /// Adds a show to the watchlist.
    async fn add_to_watchlist(&self, show_id: &str) -> Result<(), EngineError>;

    /// Removes a show from the watchlist.
    async fn remove_from_watchlist(&self, show_id: &str) -> Result<(), EngineError>;

    /// Checks if a show is currently in the watchlist.
    async fn is_in_watchlist(&self, show_id: &str) -> Result<bool, EngineError>;

    /// Retrieves progress metrics for a specific show.
    async fn get_show_progress(
        &self,
        show_id: &str,
    ) -> Result<Option<shared::models::ShowProgress>, EngineError>;

    /// Marks an episode watched or unwatched.
    async fn set_episode_watched(
        &self,
        show_id: &str,
        season_number: u32,
        episode_number: u32,
        watched: bool,
    ) -> Result<(), EngineError>;

    /// Marks all episodes of a season watched or unwatched.
    async fn set_season_watched(
        &self,
        show_id: &str,
        season_number: u32,
        watched: bool,
    ) -> Result<(), EngineError>;

    /// Marks all episodes of an entire series watched or unwatched.
    async fn set_series_watched(&self, show_id: &str, watched: bool) -> Result<(), EngineError>;

    /// Clears watch progress for an entire show.
    async fn reset_show_progress(&self, show_id: &str) -> Result<(), EngineError>;

    /// Retrieves seasons and episodes with watch status for a show.
    async fn get_show_seasons(
        &self,
        show_id: &str,
    ) -> Result<Vec<shared::models::SeasonDetail>, EngineError>;

    /// Returns catalog show IDs that are missing episodes (episodes_status = Pending) up to limit.
    async fn get_shows_missing_episodes(&self, limit: usize) -> Result<Vec<String>, EngineError>;

    /// Upserts seasons and episodes bulk in a single atomic database transaction and marks episodes_status to Completed.
    async fn upsert_seasons_and_episodes_bulk(
        &self,
        show_id: &str,
        seasons: &[shared::models::SeasonSummary],
        episodes: &[shared::models::EpisodeRecord],
    ) -> Result<(), EngineError>;

    /// Updates the episodes_status for a show.
    async fn mark_episodes_status(
        &self,
        show_id: &str,
        status: shared::models::EpisodeSyncStatus,
    ) -> Result<(), EngineError>;
}
