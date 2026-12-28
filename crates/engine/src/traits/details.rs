use async_trait::async_trait;
use shared::models::{EngineError, EpisodeRecord, RichShowDetail, SeasonSummary};

/// Unified 1-call TMDB rich show hydrator interface.
#[async_trait]
pub trait RichShowHydrator: Send + Sync {
    /// Executes single-request show hydration for `show_id` via `append_to_response`.
    async fn fetch_unified_show_detail(
        &self,
        show_id: &str,
    ) -> Result<crate::tmdb::details::RichHydrationOutcome, EngineError>;

    /// Fetches season summary and episode details for a specific show and season.
    async fn fetch_season_details(
        &self,
        show_id: &str,
        season_number: u32,
    ) -> Result<Option<(SeasonSummary, Vec<EpisodeRecord>)>, EngineError> {
        let _ = (show_id, season_number);
        Ok(None)
    }

    /// Returns `true` when `Ok(None)` from `fetch_season_details` represents an authoritative
    /// upstream HTTP 404 Not Found (rather than an unimplemented mock stub).
    fn season_none_is_authoritative_not_found(&self) -> bool {
        false
    }
}

/// Rich show details persistence and delta staleness interface.
#[async_trait]
pub trait ShowDetailStore: Send + Sync {
    /// Retrieves cached rich show detail from SQLite for `show_id`, returning `Ok(None)` if not found.
    async fn get_show_detail(&self, show_id: &str) -> Result<Option<RichShowDetail>, EngineError>;

    /// Atomically persists rich show details, video keys, provider deep links, seasons, and episodes
    /// without deleting existing `user_watch_history` records.
    async fn upsert_rich_show_detail(
        &self,
        detail: &RichShowDetail,
        seasons: &[SeasonSummary],
        episodes: &[EpisodeRecord],
    ) -> Result<(), EngineError>;

    /// Atomically persists or updates a single season and its episodes for `show_id`.
    async fn upsert_season_and_episodes(
        &self,
        show_id: &str,
        season: &SeasonSummary,
        episodes: &[EpisodeRecord],
    ) -> Result<(), EngineError> {
        let _ = (show_id, season, episodes);
        Ok(())
    }

    /// Deletes a season (and cascades its episodes) only if it has no `user_watch_history` rows.
    /// Returns `true` if a season row was deleted.
    async fn delete_season_if_unwatched(
        &self,
        show_id: &str,
        season_number: u32,
    ) -> Result<bool, EngineError> {
        let _ = (show_id, season_number);
        Ok(false)
    }

    /// Marks matching shows as stale (`needs_update = 1`) and schedules delta refresh jobs.
    async fn mark_show_stale_for_delta(&self, show_ids: &[String]) -> Result<(), EngineError>;

    /// Returns show IDs flagged with `needs_update = 1` ordered by priority DESC, popularity DESC.
    async fn get_shows_needing_update(&self, _limit: usize) -> Result<Vec<String>, EngineError> {
        Ok(Vec::new())
    }

    /// Records `last_attempted_at = CURRENT_TIMESTAMP` for a show after a sync attempt.
    async fn record_last_attempted(&self, _show_id: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Marks a show as permanently failed in the TMDB job queue.
    async fn mark_show_unavailable(&self, _show_id: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Retrieves the ISO 8601 / RFC 3339 timestamp of the last successful delta sweep, if any.
    async fn get_last_delta_sweep_at(&self) -> Result<Option<String>, EngineError> {
        Ok(None)
    }

    /// Sets the timestamp of the last successful delta sweep.
    async fn set_last_delta_sweep_at(&self, _timestamp: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Checks whether a show's details in storage are older than `max_age_secs`.
    async fn is_show_stale(&self, _show_id: &str, _max_age_secs: u64) -> Result<bool, EngineError> {
        Ok(false)
    }
}
