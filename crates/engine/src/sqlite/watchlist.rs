use async_trait::async_trait;
use shared::models::{
    EngineError, EpisodeRecord, EpisodeSyncStatus, SeasonSummary, ShowProgress, UpNextEpisode,
    WatchlistEntry,
};
use sqlx::{Pool, Sqlite};

use crate::sqlite::SqliteEngine;
use crate::traits::WatchlistStore;

impl SqliteEngine {
    async fn acquire_watchlist_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }
}

#[async_trait]
impl WatchlistStore for SqliteEngine {
    async fn get_watchlist(&self) -> Result<Vec<WatchlistEntry>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let show_rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
            r#"
            SELECT s.id, s.title, s.poster_url
            FROM watchlist w
            JOIN shows s ON w.show_id = s.id
            ORDER BY w.created_at DESC
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let mut entries = Vec::with_capacity(show_rows.len());
        for (show_id, title, poster_url) in show_rows {
            let progress = self.get_show_progress(&show_id).await?.unwrap_or_default();
            entries.push(WatchlistEntry {
                show_id,
                title,
                poster_url,
                progress,
                in_watchlist: true,
            });
        }
        Ok(entries)
    }

    async fn add_to_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        sqlx::query(
            r#"
            INSERT INTO watchlist (show_id)
            VALUES (?)
            ON CONFLICT(show_id) DO NOTHING
            "#,
        )
        .bind(show_id)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn remove_from_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        sqlx::query("DELETE FROM watchlist WHERE show_id = ?")
            .bind(show_id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn is_in_watchlist(&self, show_id: &str) -> Result<bool, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let row: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM watchlist WHERE show_id = ? LIMIT 1")
                .bind(show_id)
                .fetch_optional(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(row.is_some())
    }

    async fn get_show_progress(&self, show_id: &str) -> Result<Option<ShowProgress>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;

        // 1. Total episodes count for the show
        let total_row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM episodes WHERE show_id = ?")
            .bind(show_id)
            .fetch_one(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let total_episodes = total_row.0 as u32;

        // 2. Watched episodes count for the show
        let watched_row: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM user_watch_history WHERE show_id = ?")
                .bind(show_id)
                .fetch_one(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let watched_episodes = watched_row.0 as u32;

        let percentage = if total_episodes > 0 {
            (watched_episodes as f32 / total_episodes as f32) * 100.0
        } else {
            0.0
        };
        let is_completed = total_episodes > 0 && watched_episodes >= total_episodes;

        // 3. Find up next episode (first episode in order season ASC, episode ASC not in watch history)
        let up_next_row: Option<(i64, i64, String, Option<String>)> = sqlx::query_as(
            r#"
            SELECT e.season_number, e.episode_number, e.name, e.air_date
            FROM episodes e
            LEFT JOIN user_watch_history w
                ON e.show_id = w.show_id
                AND e.season_number = w.season_number
                AND e.episode_number = w.episode_number
            WHERE e.show_id = ? AND w.show_id IS NULL
            ORDER BY e.season_number ASC, e.episode_number ASC
            LIMIT 1
            "#,
        )
        .bind(show_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let up_next =
            up_next_row.map(
                |(season_number, episode_number, title, air_date)| UpNextEpisode {
                    season_number: season_number as u32,
                    episode_number: episode_number as u32,
                    title,
                    air_date,
                },
            );

        Ok(Some(ShowProgress {
            total_episodes,
            watched_episodes,
            percentage,
            up_next,
            is_completed,
        }))
    }

    async fn set_episode_watched(
        &self,
        show_id: &str,
        season_number: u32,
        episode_number: u32,
        watched: bool,
    ) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        if watched {
            sqlx::query(
                r#"
                INSERT INTO user_watch_history (show_id, season_number, episode_number)
                VALUES (?, ?, ?)
                ON CONFLICT(show_id, season_number, episode_number) DO NOTHING
                "#,
            )
            .bind(show_id)
            .bind(season_number as i64)
            .bind(episode_number as i64)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        } else {
            sqlx::query(
                r#"
                DELETE FROM user_watch_history
                WHERE show_id = ? AND season_number = ? AND episode_number = ?
                "#,
            )
            .bind(show_id)
            .bind(season_number as i64)
            .bind(episode_number as i64)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }
        Ok(())
    }

    async fn set_season_watched(
        &self,
        show_id: &str,
        season_number: u32,
        watched: bool,
    ) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        if watched {
            sqlx::query(
                r#"
                INSERT INTO user_watch_history (show_id, season_number, episode_number)
                SELECT show_id, season_number, episode_number
                FROM episodes
                WHERE show_id = ? AND season_number = ?
                ON CONFLICT(show_id, season_number, episode_number) DO NOTHING
                "#,
            )
            .bind(show_id)
            .bind(season_number as i64)
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        } else {
            sqlx::query(
                r#"
                DELETE FROM user_watch_history
                WHERE show_id = ? AND season_number = ?
                "#,
            )
            .bind(show_id)
            .bind(season_number as i64)
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn reset_show_progress(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        sqlx::query("DELETE FROM user_watch_history WHERE show_id = ?")
            .bind(show_id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn get_shows_missing_episodes(&self, limit: usize) -> Result<Vec<String>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let pending_val = EpisodeSyncStatus::Pending.as_db_value();

        let rows: Vec<(String,)> = sqlx::query_as(
            r#"
            SELECT id
            FROM shows
            INDEXED BY idx_shows_episodes_pacing
            WHERE episodes_status = ?
            ORDER BY popularity DESC, rowid ASC
            LIMIT ?
            "#,
        )
        .bind(pending_val)
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    async fn upsert_seasons_and_episodes_bulk(
        &self,
        show_id: &str,
        seasons: &[SeasonSummary],
        episodes: &[EpisodeRecord],
    ) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        // 1. Upsert seasons
        for season in seasons {
            sqlx::query(
                r#"
                INSERT INTO seasons (show_id, season_number, episode_count, name)
                VALUES (?, ?, ?, ?)
                ON CONFLICT(show_id, season_number) DO UPDATE SET
                    episode_count = excluded.episode_count,
                    name = excluded.name
                "#,
            )
            .bind(show_id)
            .bind(season.season_number as i64)
            .bind(season.episode_count as i64)
            .bind(&season.name)
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        // 2. Upsert episodes
        for episode in episodes {
            sqlx::query(
                r#"
                INSERT INTO episodes (show_id, season_number, episode_number, name, air_date, overview)
                VALUES (?, ?, ?, ?, ?, ?)
                ON CONFLICT(show_id, season_number, episode_number) DO UPDATE SET
                    name = excluded.name,
                    air_date = excluded.air_date,
                    overview = excluded.overview
                "#,
            )
            .bind(show_id)
            .bind(episode.season_number as i64)
            .bind(episode.episode_number as i64)
            .bind(&episode.name)
            .bind(&episode.air_date)
            .bind(&episode.overview)
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        // 3. Mark episodes_status to Completed in shows
        let completed_val = EpisodeSyncStatus::Completed.as_db_value();
        sqlx::query(
            "UPDATE shows SET episodes_status = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(completed_val)
        .bind(show_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn mark_episodes_status(
        &self,
        show_id: &str,
        status: EpisodeSyncStatus,
    ) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let status_val = status.as_db_value();
        sqlx::query(
            "UPDATE shows SET episodes_status = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(status_val)
        .bind(show_id)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }
}
