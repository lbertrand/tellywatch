use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use shared::models::EngineError;

/// A unit of work for TMDB API synchronization (`sync_show` or `sync_season`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TmdbJob {
    pub id: i64,
    pub priority: i32,
    pub popularity: f64,
    pub job_type: String,
    pub show_id: String,
    pub season_number: i32,
    pub status: i32,
    pub attempts: i32,
    pub scheduled_at: String,
    pub created_at: String,
}

/// A unit of work for remote image caching (`poster`, `backdrop`, `still`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageJob {
    pub id: i64,
    pub priority: i32,
    pub show_id: String,
    pub image_type: String,
    pub image_url: String,
    pub status: i32,
    pub attempts: i32,
    pub scheduled_at: String,
    pub created_at: String,
}

/// Season-level watch provider deep link record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonProviderRecord {
    pub show_id: String,
    pub season_number: i32,
    pub provider_id: String,
    pub provider_name: String,
    pub url: String,
    pub region: String,
}

/// Aggregate telemetry metrics for persistent job queues.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueStats {
    pub tmdb_pending: u64,
    pub tmdb_in_progress: u64,
    pub image_pending: u64,
    pub image_in_progress: u64,
}

/// Persistent job queue storage interface for atomic popping, scheduling, and lifecycle management.
#[async_trait]
pub trait QueueStore: Send + Sync {
    /// Pushes a TMDB synchronization job into `tmdb_jobs`.
    ///
    /// If an identical `(job_type, show_id, season_number)` exists:
    /// - `priority = MAX(priority, excluded.priority)`
    /// - `popularity = MAX(popularity, excluded.popularity)`
    /// - `status = 0` (re-enables if previously failed)
    /// - If priority was bumped, schedules for immediate processing (`scheduled_at = CURRENT_TIMESTAMP`).
    async fn push_tmdb_job(
        &self,
        job_type: &str,
        show_id: &str,
        season_number: i32,
        priority: i32,
        popularity: f64,
    ) -> Result<(), EngineError>;

    /// Pushes a batch of TMDB synchronization jobs into `tmdb_jobs` in a single transaction.
    async fn push_tmdb_jobs_batch(
        &self,
        jobs: &[(&str, &str, i32, i32, f64)],
    ) -> Result<(), EngineError> {
        for &(job_type, show_id, season_number, priority, popularity) in jobs {
            self.push_tmdb_job(job_type, show_id, season_number, priority, popularity)
                .await?;
        }
        Ok(())
    }

    /// Atomically claims up to `limit` available TMDB jobs ordered by `priority DESC, popularity DESC, id ASC`.
    /// Sets `status = 1` and `locked_until = now + lease_secs`.
    async fn claim_tmdb_jobs(
        &self,
        limit: usize,
        lease_secs: u32,
    ) -> Result<Vec<TmdbJob>, EngineError>;

    /// Deletes a successfully completed TMDB job.
    async fn complete_tmdb_job(&self, id: i64) -> Result<(), EngineError>;

    /// Fails a TMDB job. If `retry_backoff_secs` is `Some`, sets `status = 0` and schedules
    /// `scheduled_at = now + retry_backoff_secs`. If `None`, marks `status = 2` (terminal failure).
    async fn fail_tmdb_job(
        &self,
        id: i64,
        retry_backoff_secs: Option<u64>,
    ) -> Result<(), EngineError>;

    /// Checks whether an active (`status IN (0, 1)`) TMDB job exists for `show_id`.
    async fn is_show_pending_hydration(&self, show_id: &str) -> Result<bool, EngineError>;

    /// Pushes an image caching job into `image_jobs`.
    /// Deduplicates on `(show_id, image_type, image_url)`.
    async fn push_image_job(
        &self,
        show_id: &str,
        image_type: &str,
        image_url: &str,
        priority: i32,
    ) -> Result<(), EngineError>;

    /// Atomically claims up to `limit` available image jobs ordered by `priority DESC, id ASC`.
    /// Sets `status = 1` and `locked_until = now + lease_secs`.
    async fn claim_image_jobs(
        &self,
        limit: usize,
        lease_secs: u32,
    ) -> Result<Vec<ImageJob>, EngineError>;

    /// Deletes a successfully completed image job.
    async fn complete_image_job(&self, id: i64) -> Result<(), EngineError>;

    /// Fails an image job. If `retry_backoff_secs` is `Some`, reschedules; otherwise marks failed.
    async fn fail_image_job(
        &self,
        id: i64,
        retry_backoff_secs: Option<u64>,
    ) -> Result<(), EngineError>;

    /// Upserts season-level watch providers for a specific show and season.
    async fn insert_season_providers(
        &self,
        providers: &[SeasonProviderRecord],
    ) -> Result<(), EngineError>;

    /// Retrieves season-level watch providers for a show and season.
    async fn get_season_providers(
        &self,
        show_id: &str,
        season_number: i32,
    ) -> Result<Vec<SeasonProviderRecord>, EngineError>;

    /// Retrieves active queue statistics.
    async fn get_queue_stats(&self) -> Result<QueueStats, EngineError>;
}
