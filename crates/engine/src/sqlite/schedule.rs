use async_trait::async_trait;
use shared::models::{EngineError, ScheduleItem};

use crate::sqlite::SqliteEngine;
use crate::traits::ScheduleStore;

#[async_trait]
impl ScheduleStore for SqliteEngine {
    async fn get_filtered_schedule(&self) -> Result<Vec<ScheduleItem>, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let rows: Vec<(
            String,
            String,
            String,
            i64,
            i64,
            String,
            String,
            String,
            String,
            i64,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.air_time,
                s.provider_id,
                COALESCE(s.network_name, p.name) as provider_name,
                s.is_free_to_air,
                s.deep_link,
                s.poster_url,
                s.network_name,
                COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh
                     WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title))
                     ORDER BY
                       (CASE WHEN EXISTS (SELECT 1 FROM watchlist w WHERE w.show_id = sh.id) THEN 1 ELSE 0 END) DESC,
                       COALESCE(sh.release_year, 0) DESC,
                       COALESCE(sh.popularity, 0.0) DESC
                     LIMIT 1),
                    (SELECT sh.id FROM shows sh
                     WHERE LOWER(TRIM(sh.original_title)) = LOWER(TRIM(s.show_title))
                     ORDER BY
                       (CASE WHEN EXISTS (SELECT 1 FROM watchlist w WHERE w.show_id = sh.id) THEN 1 ELSE 0 END) DESC,
                       COALESCE(sh.release_year, 0) DESC,
                       COALESCE(sh.popularity, 0.0) DESC
                     LIMIT 1)
                ) as show_id
            FROM schedule_items s
            JOIN all_providers p ON s.provider_id = p.id
            JOIN user_subscriptions u ON s.provider_id = u.provider_id
            WHERE u.is_enabled = 1
            ORDER BY
                s.is_free_to_air DESC,
                s.air_date ASC,
                s.air_time ASC,
                s.show_title ASC
            "#,
        )
        .fetch_all(pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let items: Vec<ScheduleItem> = rows
            .into_iter()
            .map(
                |(
                    id,
                    show_title,
                    episode_title,
                    season,
                    episode,
                    air_date,
                    air_time,
                    provider_id,
                    provider_name,
                    is_free_to_air,
                    deep_link,
                    poster_url,
                    network_name,
                    show_id,
                )| {
                    ScheduleItem {
                        id,
                        show_title,
                        episode_title,
                        season_number: season as u32,
                        episode_number: episode as u32,
                        air_date,
                        air_time,
                        provider_id,
                        provider_name,
                        is_free_to_air: is_free_to_air == 1,
                        deep_link,
                        poster_url,
                        description: None,
                        network_name,
                        show_id,
                    }
                },
            )
            .collect();

        // Merge independent streaming_upcoming_drops at read time, suppressing duplicates
        // when a primary schedule_items row already covers the same show and episode.
        let streaming_items = self
            .get_streaming_upcoming_schedule_items()
            .await
            .unwrap_or_default();

        let primary_keys: Vec<(Option<String>, String, u32, u32, String)> = items
            .iter()
            .map(|i| {
                (
                    i.show_id.clone(),
                    i.show_title.trim().to_ascii_lowercase(),
                    i.season_number,
                    i.episode_number,
                    i.air_date.clone(),
                )
            })
            .collect();

        let mut merged = items;
        for s_item in streaming_items {
            if !primary_keys
                .iter()
                .any(|p| same_schedule_episode_key(p, &s_item))
            {
                merged.push(s_item);
            }
        }
        if !merged.is_empty() {
            let watched = self.load_watched_episodes_set().await;
            let ignored = self.load_ignored_filter().await;
            if !watched.is_empty() || !ignored.is_empty() {
                merged.retain(|item| {
                    let is_watched = item.season_number > 0
                        && item.episode_number > 0
                        && item.show_id.as_deref().is_some_and(|sid| {
                            watched.contains(&(
                                sid.to_string(),
                                item.season_number,
                                item.episode_number,
                            ))
                        });
                    !is_watched && !ignored.is_ignored(item.show_id.as_deref(), &item.show_title)
                });
            }
        }

        merged.sort_by(|a, b| {
            b.is_free_to_air
                .cmp(&a.is_free_to_air)
                .then_with(|| a.air_date.cmp(&b.air_date))
                .then_with(|| a.air_time.cmp(&b.air_time))
                .then_with(|| a.show_title.cmp(&b.show_title))
        });

        Ok(merged)
    }

    async fn insert_schedule_items(&self, items: &[ScheduleItem]) -> Result<(), EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let mut conn = pool
            .acquire()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let res = async {
            Self::upsert_schedule_items_in_tx(&mut conn, items).await?;

            sqlx::query("COMMIT")
                .execute(&mut *conn)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            Ok::<(), EngineError>(())
        }
        .await;

        if res.is_err() {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
        }

        res
    }

    async fn replace_tvmaze_schedule_items(
        &self,
        items: &[ScheduleItem],
    ) -> Result<(), EngineError> {
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let today = crate::pure::availability::uk_today_from_epoch_secs(now_secs);
        let prune_before = crate::pure::availability::uk_today_from_epoch_secs(
            now_secs.saturating_sub(2 * 86_400),
        );
        self.replace_tvmaze_schedule_items_with_dates(items, &today, &prune_before)
            .await
    }
}

impl SqliteEngine {
    async fn upsert_schedule_items_in_tx(
        conn: &mut sqlx::pool::PoolConnection<sqlx::Sqlite>,
        items: &[ScheduleItem],
    ) -> Result<(), EngineError> {
        for item in items {
            let provider_exists: Option<(i64,)> =
                sqlx::query_as("SELECT 1 FROM all_providers WHERE id = ?")
                    .bind(&item.provider_id)
                    .fetch_optional(&mut **conn)
                    .await
                    .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
            if provider_exists.is_none() {
                return Err(EngineError::NotFound(format!(
                    "Provider '{}' not found for schedule item '{}'",
                    item.provider_id, item.id
                )));
            }

            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air, deep_link, poster_url,
                    network_name, show_id
                )
                VALUES (
                    ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                    COALESCE(
                        ?,
                        (SELECT sh.id FROM shows sh
                         WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(?))
                         ORDER BY
                           (CASE WHEN sh.provider_ids LIKE '%' || ? || '%'
                                   OR EXISTS (SELECT 1 FROM show_providers sp WHERE sp.show_id = sh.id AND sp.provider_id = ?)
                                 THEN 1 ELSE 0 END) DESC,
                           (CASE WHEN EXISTS (SELECT 1 FROM watchlist w WHERE w.show_id = sh.id) THEN 1 ELSE 0 END) DESC,
                           COALESCE(sh.release_year, 0) DESC,
                           COALESCE(sh.popularity, 0.0) DESC
                         LIMIT 1),
                        (SELECT sh.id FROM shows sh
                         WHERE LOWER(TRIM(sh.original_title)) = LOWER(TRIM(?))
                         ORDER BY
                           (CASE WHEN sh.provider_ids LIKE '%' || ? || '%'
                                   OR EXISTS (SELECT 1 FROM show_providers sp WHERE sp.show_id = sh.id AND sp.provider_id = ?)
                                 THEN 1 ELSE 0 END) DESC,
                           (CASE WHEN EXISTS (SELECT 1 FROM watchlist w WHERE w.show_id = sh.id) THEN 1 ELSE 0 END) DESC,
                           COALESCE(sh.release_year, 0) DESC,
                           COALESCE(sh.popularity, 0.0) DESC
                         LIMIT 1)
                    )
                )
                ON CONFLICT(id) DO UPDATE SET
                    show_title = excluded.show_title,
                    episode_title = excluded.episode_title,
                    season_number = excluded.season_number,
                    episode_number = excluded.episode_number,
                    air_date = excluded.air_date,
                    air_time = excluded.air_time,
                    provider_id = excluded.provider_id,
                    is_free_to_air = excluded.is_free_to_air,
                    deep_link = excluded.deep_link,
                    poster_url = excluded.poster_url,
                    network_name = excluded.network_name,
                    show_id = COALESCE(excluded.show_id, schedule_items.show_id)
                "#,
            )
            .bind(&item.id)
            .bind(&item.show_title)
            .bind(&item.episode_title)
            .bind(item.season_number as i64)
            .bind(item.episode_number as i64)
            .bind(&item.air_date)
            .bind(&item.air_time)
            .bind(&item.provider_id)
            .bind(if item.is_free_to_air { 1i64 } else { 0i64 })
            .bind(&item.deep_link)
            .bind(&item.poster_url)
            .bind(&item.network_name)
            .bind(&item.show_id)
            .bind(&item.show_title)
            .bind(&item.provider_id)
            .bind(&item.provider_id)
            .bind(&item.show_title)
            .bind(&item.provider_id)
            .bind(&item.provider_id)
            .execute(&mut **conn)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        }

        Ok(())
    }

    /// Atomically replaces TVMaze rows on/after `today` and prunes TVMaze rows before `prune_before`.
    pub async fn replace_tvmaze_schedule_items_with_dates(
        &self,
        items: &[ScheduleItem],
        today: &str,
        prune_before: &str,
    ) -> Result<(), EngineError> {
        if items.is_empty() {
            return Ok(());
        }

        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let mut conn = pool
            .acquire()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let res = async {
            sqlx::query(
                "DELETE FROM schedule_items WHERE id LIKE 'tvmaze_%' AND (air_date >= ? OR air_date < ?)",
            )
            .bind(today)
            .bind(prune_before)
            .execute(&mut *conn)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            Self::upsert_schedule_items_in_tx(&mut conn, items).await?;

            sqlx::query("COMMIT")
                .execute(&mut *conn)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            Ok::<(), EngineError>(())
        }
        .await;

        if res.is_err() {
            let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
        }

        res
    }
}

fn same_schedule_episode_key(
    primary: &(Option<String>, String, u32, u32, String),
    item: &ScheduleItem,
) -> bool {
    let (p_show_id, p_title, p_season, p_ep, p_air_date) = primary;
    let same_show = match (p_show_id, &item.show_id) {
        (Some(id1), Some(id2)) if !id1.is_empty() && id1 == id2 => true,
        _ => {
            let t2 = item.show_title.trim().to_ascii_lowercase();
            !p_title.is_empty() && p_title == &t2
        }
    };
    if !same_show {
        return false;
    }
    if *p_season > 0 && *p_ep > 0 {
        *p_season == item.season_number && *p_ep == item.episode_number
    } else {
        *p_season == item.season_number
            && *p_ep == item.episode_number
            && p_air_date == &item.air_date
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::StorageEngine;

    #[tokio::test]
    async fn replace_tvmaze_schedule_items_prunes_old_and_replaces_future_only() {
        let dir = tempfile::tempdir().unwrap();
        let engine = SqliteEngine::new(dir.path().join("schedule_prune_test.db"));
        engine.initialize().await.unwrap();
        let pool = engine.pool().await.unwrap();

        sqlx::query(
            "INSERT INTO schedule_items (id, show_title, episode_title, season_number, episode_number, air_date, air_time, provider_id) VALUES
             ('tvmaze_old', 'Old Show', 'Ep 1', 1, 1, '2026-12-20', '20:00', 'bbc_iplayer'),
             ('tvmaze_yesterday', 'Yesterday Show', 'Ep 1', 1, 1, '2026-12-26', '20:00', 'bbc_iplayer'),
             ('tvmaze_stale_future', 'Stale Future', 'Ep 1', 1, 1, '2026-12-28', '20:00', 'bbc_iplayer'),
             ('custom_manual', 'Manual Row', 'Ep 1', 1, 1, '2026-12-20', '20:00', 'bbc_iplayer')",
        )
        .execute(&pool)
        .await
        .unwrap();

        let new_items = vec![ScheduleItem {
            id: "tvmaze_fresh".to_string(),
            show_title: "Fresh Show".to_string(),
            episode_title: "Ep 2".to_string(),
            season_number: 1,
            episode_number: 2,
            air_date: "2026-12-28".to_string(),
            air_time: "21:00".to_string(),
            provider_id: "bbc_iplayer".to_string(),
            provider_name: "BBC iPlayer".to_string(),
            is_free_to_air: true,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: Some("BBC One".to_string()),
            show_id: None,
        }];

        engine
            .replace_tvmaze_schedule_items_with_dates(&new_items, "2026-12-27", "2026-12-25")
            .await
            .unwrap();

        let ids: Vec<(String,)> = sqlx::query_as("SELECT id FROM schedule_items ORDER BY id ASC")
            .fetch_all(&pool)
            .await
            .unwrap();
        let ids: Vec<String> = ids.into_iter().map(|(id,)| id).collect();
        assert_eq!(
            ids,
            vec![
                "custom_manual".to_string(),
                "tvmaze_fresh".to_string(),
                "tvmaze_yesterday".to_string(),
            ]
        );
    }
}
