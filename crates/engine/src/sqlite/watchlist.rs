use async_trait::async_trait;
use shared::models::{EngineError, RegionalDate, WatchlistEntry};
use sqlx::{Pool, Sqlite};

use crate::sqlite::SqliteEngine;
use crate::traits::{ShowAvailabilityStore, WatchlistStore};

impl SqliteEngine {
    pub(crate) async fn acquire_watchlist_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }

    pub(crate) async fn resolve_show_id(
        &self,
        pool: &Pool<Sqlite>,
        show_id: &str,
    ) -> Result<String, EngineError> {
        let trimmed = show_id.trim();
        if trimmed.is_empty() {
            return Ok(String::new());
        }

        // 1. Direct check if ID exists in shows
        let direct: Option<(String,)> = sqlx::query_as("SELECT id FROM shows WHERE id = ? LIMIT 1")
            .bind(trimmed)
            .fetch_optional(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        if let Some((id,)) = direct {
            return Ok(id);
        }

        // 2. Fallback check by title or original_title
        let by_title: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM shows WHERE LOWER(TRIM(title)) = LOWER(TRIM(?)) OR LOWER(TRIM(original_title)) = LOWER(TRIM(?)) LIMIT 1",
        )
        .bind(trimmed)
        .bind(trimmed)
        .fetch_optional(pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        if let Some((id,)) = by_title {
            return Ok(id);
        }

        // 3. Fallback: replace hyphens with spaces (e.g. "jack-ryan" -> "jack ryan")
        if trimmed.contains('-') {
            let dehyphenated = trimmed.replace('-', " ");
            let by_dehyphen: Option<(String,)> = sqlx::query_as(
                "SELECT id FROM shows WHERE LOWER(TRIM(title)) = LOWER(TRIM(?)) OR LOWER(TRIM(original_title)) = LOWER(TRIM(?)) LIMIT 1",
            )
            .bind(&dehyphenated)
            .bind(&dehyphenated)
            .fetch_optional(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
            if let Some((id,)) = by_dehyphen {
                return Ok(id);
            }
        }

        Ok(trimmed.to_string())
    }
}

#[async_trait]
impl WatchlistStore for SqliteEngine {
    async fn get_watchlist_show_ids(&self) -> Result<Vec<String>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT show_id FROM watchlist ORDER BY created_at DESC")
                .fetch_all(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    async fn get_watchlist(&self) -> Result<Vec<WatchlistEntry>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let show_rows: Vec<(
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            r#"
            SELECT
                w.show_id,
                COALESCE(s.title, w.show_id),
                s.poster_url,
                s.provider_ids,
                sd.status,
                COALESCE(sd.origin_country, s.origin_country),
                COALESCE(sd.original_network, s.original_network)
            FROM watchlist w
            LEFT JOIN shows s ON w.show_id = s.id
            LEFT JOIN show_details sd ON w.show_id = sd.show_id
            ORDER BY w.created_at DESC
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let show_ids: Vec<String> = show_rows
            .iter()
            .map(|(show_id, _, _, _, _, _, _)| show_id.clone())
            .collect();
        let mut availability_map = self.get_show_availability_batch(&show_ids).await?;

        let mut entries = Vec::with_capacity(show_rows.len());
        for (show_id, title, poster_url, provider_ids_json, status, country, network) in show_rows {
            let mut provider_ids = provider_ids_json
                .as_deref()
                .and_then(|json| serde_json::from_str::<Vec<String>>(json).ok())
                .unwrap_or_default();
            if provider_ids.is_empty() {
                if let Some(net) = network.as_deref() {
                    if let Some(inferred) =
                        shared::models::infer_uk_provider_from_network(net, country.as_deref())
                    {
                        provider_ids.push(inferred.to_string());
                    }
                }
            }
            let availability = availability_map.remove(&show_id);
            if provider_ids.is_empty() {
                if let Some(avail) = availability.as_ref() {
                    provider_ids =
                        crate::sqlite::availability::provider_ids_from_watch_on(&avail.watch_on);
                }
            }
            let progress = availability
                .as_ref()
                .map(|a| a.progress.clone())
                .unwrap_or_default();
            entries.push(WatchlistEntry {
                show_id,
                title,
                poster_url,
                provider_ids,
                progress,
                in_watchlist: true,
                status,
                availability,
            });
        }
        Ok(entries)
    }

    async fn add_to_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let target_id = self.resolve_show_id(&pool, show_id).await?;
        sqlx::query(
            r#"
            INSERT INTO watchlist (show_id)
            VALUES (?)
            ON CONFLICT(show_id) DO NOTHING
            "#,
        )
        .bind(&target_id)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn remove_from_watchlist(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let target_id = self.resolve_show_id(&pool, show_id).await?;
        sqlx::query("DELETE FROM watchlist WHERE show_id = ?")
            .bind(&target_id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn is_in_watchlist(&self, show_id: &str) -> Result<bool, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let target_id = self.resolve_show_id(&pool, show_id).await?;
        let row: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM watchlist WHERE show_id = ? LIMIT 1")
                .bind(&target_id)
                .fetch_optional(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(row.is_some())
    }

    async fn get_show_progress(
        &self,
        show_id: &str,
    ) -> Result<Option<shared::models::ShowProgress>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let target_id = self.resolve_show_id(&pool, show_id).await?;
        let avail = self.get_show_availability(&target_id).await?;
        Ok(Some(avail.progress))
    }

    async fn set_episode_watched(
        &self,
        show_id: &str,
        season_number: u32,
        episode_number: u32,
        watched: bool,
    ) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let target_id = self.resolve_show_id(&pool, show_id).await?;
        if watched {
            sqlx::query(
                r#"
                INSERT INTO user_watch_history (show_id, season_number, episode_number)
                VALUES (?, ?, ?)
                ON CONFLICT(show_id, season_number, episode_number) DO NOTHING
                "#,
            )
            .bind(&target_id)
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
            .bind(&target_id)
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
        let target_id = self.resolve_show_id(&pool, show_id).await?;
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
            .bind(&target_id)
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
            .bind(&target_id)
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

    async fn set_series_watched(&self, show_id: &str, watched: bool) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let target_id = self.resolve_show_id(&pool, show_id).await?;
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
                WHERE show_id = ? AND season_number > 0
                ON CONFLICT(show_id, season_number, episode_number) DO NOTHING
                "#,
            )
            .bind(&target_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        } else {
            sqlx::query(
                r#"
                DELETE FROM user_watch_history
                WHERE show_id = ?
                "#,
            )
            .bind(&target_id)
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
        let target_id = self.resolve_show_id(&pool, show_id).await?;
        sqlx::query("DELETE FROM user_watch_history WHERE show_id = ?")
            .bind(&target_id)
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
        let mut target_id = self.resolve_show_id(&pool, show_id).await?;
        let mut season_rows: Vec<(i64, i64, String)> = sqlx::query_as(
            "SELECT season_number, episode_count, name FROM seasons WHERE show_id = ? ORDER BY season_number ASC",
        )
        .bind(&target_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let mut episode_rows: Vec<(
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
        .bind(&target_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        if season_rows.is_empty() && episode_rows.is_empty() {
            let resolved: Option<(String,)> = sqlx::query_as(
                "SELECT id FROM shows WHERE LOWER(TRIM(title)) = LOWER(TRIM(?)) OR LOWER(TRIM(original_title)) = LOWER(TRIM(?)) LIMIT 1",
            )
            .bind(show_id)
            .bind(show_id)
            .fetch_optional(&pool)
            .await
            .unwrap_or(None);

            if let Some((rid,)) = resolved {
                target_id = rid;
                season_rows = sqlx::query_as(
                    "SELECT season_number, episode_count, name FROM seasons WHERE show_id = ? ORDER BY season_number ASC",
                )
                .bind(&target_id)
                .fetch_all(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

                episode_rows = sqlx::query_as(
                    "SELECT season_number, episode_number, name, air_date, overview, still_path, runtime FROM episodes WHERE show_id = ? ORDER BY season_number ASC, episode_number ASC",
                )
                .bind(&target_id)
                .fetch_all(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
            }
        }

        let watched_rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT season_number, episode_number FROM user_watch_history WHERE show_id = ?",
        )
        .bind(&target_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let avail = self.get_show_availability(&target_id).await?;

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
            let (effective_air_date, regional_date) = if season_num_u32 == 0 {
                (air_date, None)
            } else {
                let rd = avail
                    .episode_status
                    .get(&(season_num_u32, episode_num_u32))
                    .cloned();
                let eff_date = match &rd {
                    Some(RegionalDate::Confirmed { date, .. })
                    | Some(RegionalDate::OriginDateOnly { date, .. }) => Some(date.clone()),
                    Some(_) => None,
                    None => None,
                };
                (eff_date, rd)
            };

            let entry = seasons_map
                .entry(season_num_u32)
                .or_insert_with(|| (format!("Season {season_num_u32}"), 0, Vec::new()));
            entry.2.push(shared::models::EpisodeDetail {
                season_number: season_num_u32,
                episode_number: episode_num_u32,
                name: episode_name,
                air_date: effective_air_date,
                overview,
                watched,
                still_path,
                runtime: runtime.map(|r| r as u32),
                regional_date,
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
}
