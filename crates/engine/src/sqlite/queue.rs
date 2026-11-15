use async_trait::async_trait;
use shared::models::EngineError;
use sqlx::{Pool, Sqlite};

use crate::sqlite::SqliteEngine;
use crate::traits::{QueueStats, QueueStore, TmdbJob};

type TmdbJobRow = (
    i64,
    i32,
    f64,
    String,
    String,
    i32,
    i32,
    i32,
    Option<String>,
    Option<String>,
);

impl SqliteEngine {
    async fn queue_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool()
            .await
            .ok_or_else(|| EngineError::DatabaseError("Database pool not initialized".to_string()))
    }

    async fn try_claim_pending_tmdb_jobs(
        &self,
        pool: &Pool<Sqlite>,
        limit: usize,
        lease_secs: u32,
    ) -> Result<Vec<TmdbJob>, EngineError> {
        let rows: Vec<TmdbJobRow> = sqlx::query_as(
            r#"
            UPDATE tmdb_jobs
            SET status = 1,
                locked_until = datetime('now', '+' || ? || ' seconds'),
                attempts = attempts + 1
            WHERE id IN (
                SELECT id FROM tmdb_jobs
                WHERE status = 0
                  AND scheduled_at <= CURRENT_TIMESTAMP
                ORDER BY priority DESC, popularity DESC, id ASC
                LIMIT ?
            )
            RETURNING id, priority, popularity, job_type, show_id, season_number, status, attempts,
                      COALESCE(scheduled_at, CURRENT_TIMESTAMP),
                      COALESCE(created_at, CURRENT_TIMESTAMP)
            "#,
        )
        .bind(lease_secs as i64)
        .bind(limit as i64)
        .fetch_all(pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to claim TMDB jobs: {e}")))?;

        let mut jobs: Vec<TmdbJob> = rows
            .into_iter()
            .map(
                |(
                    id,
                    priority,
                    popularity,
                    job_type,
                    show_id,
                    season_number,
                    status,
                    attempts,
                    scheduled_at,
                    created_at,
                )| TmdbJob {
                    id,
                    priority,
                    popularity,
                    job_type,
                    show_id,
                    season_number,
                    status,
                    attempts,
                    scheduled_at: scheduled_at.unwrap_or_default(),
                    created_at: created_at.unwrap_or_default(),
                },
            )
            .collect();

        jobs.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| b.popularity.total_cmp(&a.popularity))
                .then_with(|| a.id.cmp(&b.id))
        });

        Ok(jobs)
    }
}

#[async_trait]
impl QueueStore for SqliteEngine {
    async fn push_tmdb_job(
        &self,
        job_type: &str,
        show_id: &str,
        season_number: i32,
        priority: i32,
        popularity: f64,
    ) -> Result<(), EngineError> {
        let pool = self.queue_pool().await?;
        sqlx::query(
            r#"
            INSERT INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number)
            VALUES (?, ?, ?, ?, ?)
            ON CONFLICT(job_type, show_id, season_number) DO UPDATE SET
                priority = MAX(tmdb_jobs.priority, excluded.priority),
                popularity = MAX(tmdb_jobs.popularity, excluded.popularity),
                status = CASE WHEN tmdb_jobs.status = 2 THEN 0 ELSE tmdb_jobs.status END,
                scheduled_at = CASE WHEN excluded.priority > tmdb_jobs.priority THEN CURRENT_TIMESTAMP ELSE tmdb_jobs.scheduled_at END
            "#,
        )
        .bind(priority)
        .bind(popularity)
        .bind(job_type)
        .bind(show_id)
        .bind(season_number)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to push TMDB job: {e}")))?;

        Ok(())
    }

    async fn push_tmdb_jobs_batch(
        &self,
        jobs: &[(&str, &str, i32, i32, f64)],
    ) -> Result<(), EngineError> {
        if jobs.is_empty() {
            return Ok(());
        }
        let pool = self.queue_pool().await?;

        for chunk in jobs.chunks(500) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number) ",
            );
            qb.push_values(
                chunk,
                |mut b, &(job_type, show_id, season_number, priority, popularity)| {
                    b.push_bind(priority)
                        .push_bind(popularity)
                        .push_bind(job_type)
                        .push_bind(show_id)
                        .push_bind(season_number);
                },
            );
            qb.push(
                " ON CONFLICT(job_type, show_id, season_number) DO UPDATE SET \
                  priority = MAX(tmdb_jobs.priority, excluded.priority), \
                  popularity = MAX(tmdb_jobs.popularity, excluded.popularity), \
                  status = CASE WHEN tmdb_jobs.status = 2 THEN 0 ELSE tmdb_jobs.status END, \
                  scheduled_at = CASE WHEN excluded.priority > tmdb_jobs.priority THEN CURRENT_TIMESTAMP ELSE tmdb_jobs.scheduled_at END",
            );
            qb.build()
                .execute(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        Ok(())
    }

    async fn claim_tmdb_jobs(
        &self,
        limit: usize,
        lease_secs: u32,
    ) -> Result<Vec<TmdbJob>, EngineError> {
        let pool = self.queue_pool().await?;

        // 1. Atomically claim top priority pending jobs first (fast path, single SQLite write)
        let mut jobs = self
            .try_claim_pending_tmdb_jobs(&pool, limit, lease_secs)
            .await?;

        // 2. Only check for and recover expired leases when no pending jobs were claimed
        if jobs.is_empty() {
            let has_expired: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM tmdb_jobs WHERE status = 1 AND locked_until < CURRENT_TIMESTAMP)",
            )
            .fetch_one(&pool)
            .await
            .unwrap_or(false);

            if has_expired {
                let _ = sqlx::query(
                    "UPDATE tmdb_jobs SET status = 0, locked_until = NULL WHERE status = 1 AND locked_until < CURRENT_TIMESTAMP",
                )
                .execute(&pool)
                .await;
                jobs = self
                    .try_claim_pending_tmdb_jobs(&pool, limit, lease_secs)
                    .await?;
            }
        }

        Ok(jobs)
    }

    async fn complete_tmdb_job(&self, id: i64) -> Result<(), EngineError> {
        let pool = self.queue_pool().await?;
        sqlx::query("DELETE FROM tmdb_jobs WHERE id = ?")
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| {
                EngineError::DatabaseError(format!("Failed to complete TMDB job {id}: {e}"))
            })?;
        Ok(())
    }

    async fn fail_tmdb_job(
        &self,
        id: i64,
        retry_backoff_secs: Option<u64>,
    ) -> Result<(), EngineError> {
        let pool = self.queue_pool().await?;
        if let Some(backoff) = retry_backoff_secs {
            sqlx::query(
                r#"
                UPDATE tmdb_jobs
                SET status = 0,
                    locked_until = NULL,
                    scheduled_at = datetime('now', '+' || ? || ' seconds')
                WHERE id = ?
                "#,
            )
            .bind(backoff as i64)
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| {
                EngineError::DatabaseError(format!("Failed to reschedule TMDB job {id}: {e}"))
            })?;
        } else {
            sqlx::query(
                r#"
                UPDATE tmdb_jobs
                SET status = 2,
                    locked_until = NULL
                WHERE id = ?
                "#,
            )
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| {
                EngineError::DatabaseError(format!("Failed to fail TMDB job {id}: {e}"))
            })?;
        }

        Ok(())
    }

    async fn is_show_pending_hydration(&self, show_id: &str) -> Result<bool, EngineError> {
        let pool = self.queue_pool().await?;
        let is_pending: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM tmdb_jobs WHERE show_id = ? AND status IN (0, 1))",
        )
        .bind(show_id)
        .fetch_one(&pool)
        .await
        .unwrap_or(false);

        Ok(is_pending)
    }

    async fn has_high_priority_tmdb_job(
        &self,
        show_id: &str,
        min_priority: i32,
    ) -> Result<bool, EngineError> {
        let pool = self.queue_pool().await?;
        let is_queued: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM tmdb_jobs WHERE show_id = ? AND status IN (0, 1) AND priority >= ?)",
        )
        .bind(show_id)
        .bind(min_priority)
        .fetch_one(&pool)
        .await
        .unwrap_or(false);

        Ok(is_queued)
    }

    async fn get_queue_stats(&self) -> Result<QueueStats, EngineError> {
        let pool = self.queue_pool().await?;
        let stats: (i64, i64) = sqlx::query_as(
            r#"
            SELECT
                (SELECT COUNT(*) FROM tmdb_jobs WHERE status = 0),
                (SELECT COUNT(*) FROM tmdb_jobs WHERE status = 1)
            "#,
        )
        .fetch_one(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to query queue stats: {e}")))?;

        Ok(QueueStats {
            tmdb_pending: stats.0 as u64,
            tmdb_in_progress: stats.1 as u64,
        })
    }
}
