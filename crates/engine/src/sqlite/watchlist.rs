use async_trait::async_trait;
use shared::models::{
    EngineError, EpisodeRecord, EpisodeSyncStatus, SeasonSummary, ShowProgress, WatchedEpisode,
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
            SELECT w.show_id, COALESCE(s.title, w.show_id), s.poster_url
            FROM watchlist w
            LEFT JOIN shows s ON w.show_id = s.id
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

        // 1. Fetch episodes for the show ordered by season_number ASC, episode_number ASC
        let episode_rows: Vec<(i64, i64, String, Option<String>)> = sqlx::query_as(
            r#"
            SELECT season_number, episode_number, name, air_date
            FROM episodes
            WHERE show_id = ?
            ORDER BY season_number ASC, episode_number ASC
            "#,
        )
        .bind(show_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        // 2. Fetch watched episodes for the show
        let watched_rows: Vec<(i64, i64, Option<i64>)> = sqlx::query_as(
            r#"
            SELECT season_number, episode_number, CAST(strftime('%s', watched_at) AS INTEGER)
            FROM user_watch_history
            WHERE show_id = ?
            "#,
        )
        .bind(show_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let episodes: Vec<EpisodeRecord> = episode_rows
            .into_iter()
            .map(
                |(season_number, episode_number, name, air_date)| EpisodeRecord {
                    show_id: show_id.to_string(),
                    season_number: season_number as u32,
                    episode_number: episode_number as u32,
                    name,
                    air_date,
                    overview: None,
                    still_path: None,
                    runtime: None,
                },
            )
            .collect();

        let watched: Vec<WatchedEpisode> = watched_rows
            .into_iter()
            .map(
                |(season_number, episode_number, watched_at)| WatchedEpisode {
                    season_number: season_number as u32,
                    episode_number: episode_number as u32,
                    watched_at: watched_at.unwrap_or(0) as u64,
                },
            )
            .collect();

        let progress = crate::pure::UpNextEngine::calculate_progress(&episodes, &watched);
        Ok(Some(progress))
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

    async fn get_show_seasons(
        &self,
        show_id: &str,
    ) -> Result<Vec<shared::models::SeasonDetail>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let season_rows: Vec<(i64, i64, String)> = sqlx::query_as(
            "SELECT season_number, episode_count, name FROM seasons WHERE show_id = ? ORDER BY season_number ASC",
        )
        .bind(show_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let episode_rows: Vec<(
            i64,
            i64,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
        )> = sqlx::query_as(
            "SELECT season_number, episode_number, name, air_date, overview, still_path, runtime FROM episodes WHERE show_id = ? ORDER BY season_number ASC, episode_number ASC",
        )
        .bind(show_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let watched_rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT season_number, episode_number FROM user_watch_history WHERE show_id = ?",
        )
        .bind(show_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let watched_set: std::collections::HashSet<(u32, u32)> = watched_rows
            .into_iter()
            .map(|(season_num, episode_num)| (season_num as u32, episode_num as u32))
            .collect();

        let mut seasons_map: std::collections::BTreeMap<
            u32,
            (String, u32, Vec<shared::models::EpisodeDetail>),
        > = std::collections::BTreeMap::new();

        for (season_number, episode_count, season_name) in season_rows {
            seasons_map.insert(
                season_number as u32,
                (season_name, episode_count as u32, Vec::new()),
            );
        }

        for (
            season_number,
            episode_number,
            episode_name,
            air_date,
            overview,
            still_path,
            runtime,
        ) in episode_rows
        {
            let season_num_u32 = season_number as u32;
            let episode_num_u32 = episode_number as u32;
            let watched = watched_set.contains(&(season_num_u32, episode_num_u32));
            let entry = seasons_map
                .entry(season_num_u32)
                .or_insert_with(|| (format!("Season {season_num_u32}"), 0, Vec::new()));
            entry.2.push(shared::models::EpisodeDetail {
                season_number: season_num_u32,
                episode_number: episode_num_u32,
                name: episode_name,
                air_date,
                overview,
                watched,
                still_path,
                runtime: runtime.map(|r| r as u32),
            });
        }

        let result = seasons_map
            .into_iter()
            .map(|(season_number, (season_name, episode_count, episodes))| {
                let actual_count = if episode_count == 0 {
                    episodes.len() as u32
                } else {
                    episode_count
                };
                shared::models::SeasonDetail {
                    season_number,
                    episode_count: actual_count,
                    name: season_name,
                    episodes,
                }
            })
            .collect();

        Ok(result)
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
        let mut conn = pool
            .acquire()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let res = async {
            // 1. Upsert seasons
            for season in seasons {
                sqlx::query(
                    r#"
                    INSERT INTO seasons (show_id, season_number, episode_count, name, poster_url, overview)
                    VALUES (?, ?, ?, ?, ?, ?)
                    ON CONFLICT(show_id, season_number) DO UPDATE SET
                        episode_count = excluded.episode_count,
                        name = excluded.name,
                        poster_url = COALESCE(excluded.poster_url, seasons.poster_url),
                        overview = COALESCE(excluded.overview, seasons.overview)
                    "#,
                )
                .bind(show_id)
                .bind(season.season_number as i64)
                .bind(season.episode_count as i64)
                .bind(&season.name)
                .bind(&season.poster_url)
                .bind(&season.overview)
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
            }

            // 2. Upsert episodes
            for episode in episodes {
                sqlx::query(
                    r#"
                    INSERT INTO episodes (show_id, season_number, episode_number, name, air_date, overview, still_path, runtime)
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(show_id, season_number, episode_number) DO UPDATE SET
                        name = excluded.name,
                        air_date = excluded.air_date,
                        overview = excluded.overview,
                        still_path = COALESCE(excluded.still_path, episodes.still_path),
                        runtime = COALESCE(excluded.runtime, episodes.runtime)
                    "#,
                )
                .bind(show_id)
                .bind(episode.season_number as i64)
                .bind(episode.episode_number as i64)
                .bind(&episode.name)
                .bind(&episode.air_date)
                .bind(&episode.overview)
                .bind(&episode.still_path)
                .bind(episode.runtime.map(|r| r as i64))
                .execute(&mut *conn)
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
            .execute(&mut *conn)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

            sqlx::query("COMMIT")
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

            Ok::<(), EngineError>(())
        }
        .await;

        if res.is_err() {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
        }

        res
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
