use async_trait::async_trait;
use shared::models::EngineError;
use sqlx::{Pool, Sqlite};

use crate::sqlite::SqliteEngine;
use crate::traits::{ImageJob, QueueStats, QueueStore, SeasonProviderRecord, TmdbJob};

impl SqliteEngine {
    async fn queue_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool()
            .await
            .ok_or_else(|| EngineError::DatabaseError("Database pool not initialized".to_string()))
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

    async fn claim_tmdb_jobs(
        &self,
        limit: usize,
        lease_secs: u32,
    ) -> Result<Vec<TmdbJob>, EngineError> {
        let pool = self.queue_pool().await?;
        let rows: Vec<(i64, i32, f64, String, String, i32, i32, i32, Option<String>, Option<String>)> = sqlx::query_as(
            r#"
            UPDATE tmdb_jobs
            SET status = 1,
                locked_until = datetime('now', '+' || ? || ' seconds'),
                attempts = attempts + 1
            WHERE id IN (
                SELECT id FROM tmdb_jobs
                WHERE (status = 0 OR (status = 1 AND locked_until < CURRENT_TIMESTAMP))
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
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to claim TMDB jobs: {e}")))?;

        let mut jobs: Vec<TmdbJob> = rows
            .into_iter()
            .map(|(id, priority, popularity, job_type, show_id, season_number, status, attempts, scheduled_at, created_at)| TmdbJob {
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
            })
            .collect();

        jobs.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| b.popularity.total_cmp(&a.popularity))
                .then_with(|| a.id.cmp(&b.id))
        });

        Ok(jobs)
    }

    async fn complete_tmdb_job(&self, id: i64) -> Result<(), EngineError> {
        let pool = self.queue_pool().await?;
        sqlx::query("DELETE FROM tmdb_jobs WHERE id = ?")
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(format!("Failed to complete TMDB job {id}: {e}")))?;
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
            .map_err(|e| EngineError::DatabaseError(format!("Failed to reschedule TMDB job {id}: {e}")))?;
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
            .map_err(|e| EngineError::DatabaseError(format!("Failed to fail TMDB job {id}: {e}")))?;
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

    async fn push_image_job(
        &self,
        show_id: &str,
        image_type: &str,
        image_url: &str,
        priority: i32,
    ) -> Result<(), EngineError> {
        let pool = self.queue_pool().await?;
        sqlx::query(
            r#"
            INSERT INTO image_jobs (priority, show_id, image_type, image_url)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(show_id, image_type, image_url) DO UPDATE SET
                priority = MAX(image_jobs.priority, excluded.priority),
                status = CASE WHEN image_jobs.status = 2 THEN 0 ELSE image_jobs.status END,
                scheduled_at = CASE WHEN excluded.priority > image_jobs.priority THEN CURRENT_TIMESTAMP ELSE image_jobs.scheduled_at END
            "#,
        )
        .bind(priority)
        .bind(show_id)
        .bind(image_type)
        .bind(image_url)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to push image job: {e}")))?;

        Ok(())
    }

    async fn claim_image_jobs(
        &self,
        limit: usize,
        lease_secs: u32,
    ) -> Result<Vec<ImageJob>, EngineError> {
        let pool = self.queue_pool().await?;
        let rows: Vec<(i64, i32, String, String, String, i32, i32, Option<String>, Option<String>)> = sqlx::query_as(
            r#"
            UPDATE image_jobs
            SET status = 1,
                locked_until = datetime('now', '+' || ? || ' seconds'),
                attempts = attempts + 1
            WHERE id IN (
                SELECT id FROM image_jobs
                WHERE (status = 0 OR (status = 1 AND locked_until < CURRENT_TIMESTAMP))
                  AND scheduled_at <= CURRENT_TIMESTAMP
                ORDER BY priority DESC, id ASC
                LIMIT ?
            )
            RETURNING id, priority, show_id, image_type, image_url, status, attempts,
                      COALESCE(scheduled_at, CURRENT_TIMESTAMP),
                      COALESCE(created_at, CURRENT_TIMESTAMP)
            "#,
        )
        .bind(lease_secs as i64)
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to claim image jobs: {e}")))?;

        let mut jobs: Vec<ImageJob> = rows
            .into_iter()
            .map(|(id, priority, show_id, image_type, image_url, status, attempts, scheduled_at, created_at)| ImageJob {
                id,
                priority,
                show_id,
                image_type,
                image_url,
                status,
                attempts,
                scheduled_at: scheduled_at.unwrap_or_default(),
                created_at: created_at.unwrap_or_default(),
            })
            .collect();

        jobs.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.id.cmp(&b.id))
        });

        Ok(jobs)
    }

    async fn complete_image_job(&self, id: i64) -> Result<(), EngineError> {
        let pool = self.queue_pool().await?;
        sqlx::query("DELETE FROM image_jobs WHERE id = ?")
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(format!("Failed to complete image job {id}: {e}")))?;
        Ok(())
    }

    async fn fail_image_job(
        &self,
        id: i64,
        retry_backoff_secs: Option<u64>,
    ) -> Result<(), EngineError> {
        let pool = self.queue_pool().await?;
        if let Some(backoff) = retry_backoff_secs {
            sqlx::query(
                r#"
                UPDATE image_jobs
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
            .map_err(|e| EngineError::DatabaseError(format!("Failed to reschedule image job {id}: {e}")))?;
        } else {
            sqlx::query(
                r#"
                UPDATE image_jobs
                SET status = 2,
                    locked_until = NULL
                WHERE id = ?
                "#,
            )
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(format!("Failed to fail image job {id}: {e}")))?;
        }

        Ok(())
    }

    async fn insert_season_providers(
        &self,
        providers: &[SeasonProviderRecord],
    ) -> Result<(), EngineError> {
        if providers.is_empty() {
            return Ok(());
        }
        let pool = self.queue_pool().await?;
        for p in providers {
            sqlx::query(
                r#"
                INSERT OR REPLACE INTO season_providers (show_id, season_number, provider_id, provider_name, url, region)
                VALUES (?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(&p.show_id)
            .bind(p.season_number)
            .bind(&p.provider_id)
            .bind(&p.provider_name)
            .bind(&p.url)
            .bind(&p.region)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(format!("Failed to insert season provider: {e}")))?;
        }

        Ok(())
    }

    async fn get_season_providers(
        &self,
        show_id: &str,
        season_number: i32,
    ) -> Result<Vec<SeasonProviderRecord>, EngineError> {
        let pool = self.queue_pool().await?;
        let rows: Vec<(String, i32, String, String, String, String)> = sqlx::query_as(
            r#"
            SELECT show_id, season_number, provider_id, provider_name, url, region
            FROM season_providers
            WHERE show_id = ? AND season_number = ?
            ORDER BY provider_name ASC
            "#,
        )
        .bind(show_id)
        .bind(season_number)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to query season providers: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|(show_id, season_number, provider_id, provider_name, url, region)| SeasonProviderRecord {
                show_id,
                season_number,
                provider_id,
                provider_name,
                url,
                region,
            })
            .collect())
    }

    async fn get_queue_stats(&self) -> Result<QueueStats, EngineError> {
        let pool = self.queue_pool().await?;
        let stats: (i64, i64, i64, i64) = sqlx::query_as(
            r#"
            SELECT
                (SELECT COUNT(*) FROM tmdb_jobs WHERE status = 0),
                (SELECT COUNT(*) FROM tmdb_jobs WHERE status = 1),
                (SELECT COUNT(*) FROM image_jobs WHERE status = 0),
                (SELECT COUNT(*) FROM image_jobs WHERE status = 1)
            "#,
        )
        .fetch_one(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to query queue stats: {e}")))?;

        Ok(QueueStats {
            tmdb_pending: stats.0 as u64,
            tmdb_in_progress: stats.1 as u64,
            image_pending: stats.2 as u64,
            image_in_progress: stats.3 as u64,
        })
    }
}
