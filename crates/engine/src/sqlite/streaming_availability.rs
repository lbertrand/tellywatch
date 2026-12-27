use std::collections::HashSet;

use async_trait::async_trait;
use shared::models::{
    matches_sky_or_now_subscription, matches_subscription, EngineError, RawScheduleDrop,
    ScheduleItem,
};

use crate::pure::streaming_availability::{
    StreamingAvailabilitySyncMetadata, StreamingUpcomingDrop,
};
use crate::sqlite::SqliteEngine;
use crate::traits::StreamingAvailabilityStore;

/// Resolves a stored `streaming_upcoming_drops` provider row against the user's enabled
/// subscriptions, mapping `now_tv` <-> `sky_tv` when only one is subscribed.
fn resolve_streaming_provider_for_subscriptions(
    provider_id: &str,
    provider_name: &str,
    service_name: &str,
    enabled_providers: &HashSet<String>,
) -> Option<(String, String, Option<String>)> {
    if !matches_sky_or_now_subscription(provider_id, enabled_providers) {
        return None;
    }
    if enabled_providers.contains(provider_id) {
        return Some((
            provider_id.to_string(),
            provider_name.to_string(),
            Some(service_name.to_string()),
        ));
    }
    if provider_id == "now_tv" && matches_subscription("sky_tv", enabled_providers) {
        return Some((
            "sky_tv".to_string(),
            "Sky TV".to_string(),
            Some("NOW / Sky".to_string()),
        ));
    }
    if provider_id == "sky_tv" && matches_subscription("now_tv", enabled_providers) {
        return Some((
            "now_tv".to_string(),
            "NOW".to_string(),
            Some("NOW / Sky".to_string()),
        ));
    }
    let matched_id = enabled_providers
        .iter()
        .find(|p| {
            let clean = p.trim().to_ascii_lowercase().replace(['-', ' '], "_");
            let single: HashSet<String> = [clean].into_iter().collect();
            matches_subscription(provider_id, &single)
        })
        .cloned()
        .unwrap_or_else(|| provider_id.to_string());
    Some((
        matched_id,
        provider_name.to_string(),
        Some(service_name.to_string()),
    ))
}

#[async_trait]
impl StreamingAvailabilityStore for SqliteEngine {
    async fn replace_streaming_upcoming_drops(
        &self,
        region: &str,
        drops: &[StreamingUpcomingDrop],
        synced_at: &str,
    ) -> Result<usize, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let valid_providers: HashSet<String> = sqlx::query_scalar("SELECT id FROM all_providers")
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?
            .into_iter()
            .collect();

        sqlx::query("DELETE FROM streaming_upcoming_drops")
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let mut inserted = 0usize;

        for drop in drops {
            if !valid_providers.contains(&drop.provider_id) {
                continue;
            }

            let mut matched: Option<(String, String, Option<String>)> = None;

            if let Some(ref tmdb_id) = drop.tmdb_id {
                matched =
                    sqlx::query_as("SELECT id, title, poster_url FROM shows WHERE id = ? LIMIT 1")
                        .bind(tmdb_id)
                        .fetch_optional(&mut *tx)
                        .await
                        .unwrap_or(None);
            }

            if matched.is_none() {
                if let Some(ref imdb_id) = drop.imdb_id {
                    matched = sqlx::query_as(
                        "SELECT id, title, poster_url FROM shows WHERE imdb_id = ? LIMIT 1",
                    )
                    .bind(imdb_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .unwrap_or(None);
                }
            }

            if matched.is_none() {
                matched = sqlx::query_as(
                    "SELECT id, title, poster_url FROM shows \
                     WHERE LOWER(TRIM(title)) = LOWER(TRIM(?)) \
                     ORDER BY COALESCE(release_year, 0) DESC, COALESCE(popularity, 0.0) DESC \
                     LIMIT 1",
                )
                .bind(&drop.show_title)
                .fetch_optional(&mut *tx)
                .await
                .unwrap_or(None);
            }

            let (show_id, show_title, poster_url, episode_title) = if let Some((
                sid,
                canonical_title,
                poster,
            )) = matched
            {
                let ep_name: Option<String> = sqlx::query_scalar(
                        "SELECT name FROM episodes WHERE show_id = ? AND season_number = ? AND episode_number = ? LIMIT 1",
                    )
                    .bind(&sid)
                    .bind(drop.season_number as i64)
                    .bind(drop.episode_number as i64)
                    .fetch_optional(&mut *tx)
                    .await
                    .ok()
                    .flatten()
                    .filter(|n: &String| !n.trim().is_empty());

                (
                    Some(sid),
                    canonical_title,
                    poster,
                    ep_name.unwrap_or_else(|| drop.episode_title.clone()),
                )
            } else {
                (
                    None,
                    drop.show_title.clone(),
                    None,
                    drop.episode_title.clone(),
                )
            };

            sqlx::query(
                r#"
                INSERT INTO streaming_upcoming_drops (
                    id, show_id, tmdb_id, imdb_id, show_title, episode_title,
                    season_number, episode_number, air_date, provider_id,
                    service_name, is_free_to_air, deep_link, poster_url
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    show_id = excluded.show_id,
                    tmdb_id = excluded.tmdb_id,
                    imdb_id = excluded.imdb_id,
                    show_title = excluded.show_title,
                    episode_title = excluded.episode_title,
                    season_number = excluded.season_number,
                    episode_number = excluded.episode_number,
                    air_date = excluded.air_date,
                    provider_id = excluded.provider_id,
                    service_name = excluded.service_name,
                    is_free_to_air = excluded.is_free_to_air,
                    deep_link = excluded.deep_link,
                    poster_url = excluded.poster_url
                "#,
            )
            .bind(&drop.id)
            .bind(&show_id)
            .bind(&drop.tmdb_id)
            .bind(&drop.imdb_id)
            .bind(&show_title)
            .bind(&episode_title)
            .bind(drop.season_number as i64)
            .bind(drop.episode_number as i64)
            .bind(&drop.air_date)
            .bind(&drop.provider_id)
            .bind(&drop.service_name)
            .bind(if drop.is_free_to_air { 1i64 } else { 0i64 })
            .bind(&drop.deep_link)
            .bind(&poster_url)
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

            inserted += 1;
        }

        sqlx::query(
            "INSERT INTO streaming_availability_sync_metadata (id, region, last_synced_at, item_count) \
             VALUES (1, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET \
               region = excluded.region, \
               last_synced_at = excluded.last_synced_at, \
               item_count = excluded.item_count",
        )
        .bind(region.trim().to_uppercase())
        .bind(synced_at)
        .bind(inserted as i64)
        .execute(&mut *tx)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(inserted)
    }

    async fn get_streaming_availability_sync_metadata(
        &self,
    ) -> Result<Option<StreamingAvailabilitySyncMetadata>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let row: Option<(String, String, i64)> = sqlx::query_as(
            "SELECT region, last_synced_at, item_count FROM streaming_availability_sync_metadata WHERE id = 1",
        )
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(row.map(
            |(region, last_synced_at, item_count)| StreamingAvailabilitySyncMetadata {
                region,
                last_synced_at,
                item_count: item_count.max(0) as u64,
            },
        ))
    }

    async fn clear_streaming_upcoming_drops(&self) -> Result<u64, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let res = sqlx::query("DELETE FROM streaming_upcoming_drops")
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        sqlx::query("DELETE FROM streaming_availability_sync_metadata WHERE id = 1")
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(res.rows_affected())
    }
}

impl SqliteEngine {
    /// Loads `(show_id, season_number, episode_number)` for all regular watched episodes.
    pub(crate) async fn load_watched_episodes_set(&self) -> HashSet<(String, u32, u32)> {
        let Some(pool) = self.pool().await else {
            return HashSet::new();
        };
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT show_id, season_number, episode_number FROM user_watch_history \
             WHERE season_number > 0 AND episode_number > 0",
        )
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

        rows.into_iter()
            .filter_map(|(sid, s, e)| {
                if s > 0 && e > 0 {
                    Some((sid, s as u32, e as u32))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Returns enabled-subscription `streaming_upcoming_drops` within `[start_date, start_date + window_days]`.
    pub(crate) async fn get_streaming_upcoming_dashboard_drops(
        &self,
        start_date: &str,
        window_days: u32,
        premieres_only: bool,
        enabled_providers: &HashSet<String>,
    ) -> Result<Vec<RawScheduleDrop>, EngineError> {
        if enabled_providers.is_empty() {
            return Ok(Vec::new());
        }
        let pool = self.acquire_watchlist_pool().await?;
        let window_mod = format!("+{window_days} days");

        type Row = (
            String,
            Option<String>,
            String,
            String,
            i64,
            i64,
            String,
            String,
            String,
            String,
            Option<String>,
            i64,
        );

        let sql = if premieres_only {
            r#"
            SELECT
                s.id,
                COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as show_id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.provider_id,
                p.name as provider_name,
                s.service_name,
                COALESCE(
                    s.poster_url,
                    (SELECT sh.poster_url FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.poster_url FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as poster_url,
                s.is_free_to_air
            FROM streaming_upcoming_drops s
            JOIN all_providers p ON s.provider_id = p.id
            WHERE s.season_number = 1
              AND s.episode_number = 1
              AND s.air_date >= ?
              AND s.air_date <= DATE(?, ?)
              AND (
                EXISTS (
                  SELECT 1 FROM watchlist w
                  WHERE w.show_id = COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                  )
                )
                OR (
                  CASE
                    WHEN EXISTS (
                      SELECT 1 FROM episodes e
                      WHERE e.show_id = s.show_id
                        AND e.season_number = s.season_number
                        AND e.episode_number = s.episode_number
                    ) THEN EXISTS (
                      SELECT 1 FROM episodes e
                      WHERE e.show_id = s.show_id
                        AND e.season_number = s.season_number
                        AND e.episode_number = s.episode_number
                        AND (e.air_date IS NULL OR e.air_date >= DATE(?, '-540 days'))
                    )
                    ELSE s.show_id IS NULL OR EXISTS (
                      SELECT 1 FROM shows sh
                      WHERE sh.id = s.show_id
                        AND (sh.release_year IS NULL OR sh.release_year >= CAST(strftime('%Y', ?) AS INTEGER) - 2)
                    )
                  END
                )
              )
              AND NOT EXISTS (
                SELECT 1 FROM user_watch_history wh
                WHERE wh.show_id = COALESCE(
                  s.show_id,
                  (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                )
                  AND wh.season_number = s.season_number
                  AND wh.episode_number = s.episode_number
              )
            ORDER BY s.air_date ASC, s.show_title ASC
            "#
        } else {
            r#"
            SELECT
                s.id,
                COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as show_id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.provider_id,
                p.name as provider_name,
                s.service_name,
                COALESCE(
                    s.poster_url,
                    (SELECT sh.poster_url FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.poster_url FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as poster_url,
                s.is_free_to_air
            FROM streaming_upcoming_drops s
            JOIN all_providers p ON s.provider_id = p.id
            WHERE s.air_date >= ?
              AND s.air_date <= DATE(?, ?)
              AND (
                EXISTS (
                  SELECT 1 FROM watchlist w
                  WHERE w.show_id = COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                  )
                )
                OR (
                  CASE
                    WHEN EXISTS (
                      SELECT 1 FROM episodes e
                      WHERE e.show_id = s.show_id
                        AND e.season_number = s.season_number
                        AND e.episode_number = s.episode_number
                    ) THEN EXISTS (
                      SELECT 1 FROM episodes e
                      WHERE e.show_id = s.show_id
                        AND e.season_number = s.season_number
                        AND e.episode_number = s.episode_number
                        AND (e.air_date IS NULL OR e.air_date >= DATE(?, '-540 days'))
                    )
                    ELSE s.show_id IS NULL OR EXISTS (
                      SELECT 1 FROM shows sh
                      WHERE sh.id = s.show_id
                        AND (sh.release_year IS NULL OR sh.release_year >= CAST(strftime('%Y', ?) AS INTEGER) - 2)
                    )
                  END
                )
              )
              AND NOT EXISTS (
                SELECT 1 FROM user_watch_history wh
                WHERE wh.show_id = COALESCE(
                  s.show_id,
                  (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                )
                  AND wh.season_number = s.season_number
                  AND wh.episode_number = s.episode_number
              )
            ORDER BY s.air_date ASC, s.show_title ASC
            "#
        };

        let rows: Vec<Row> = sqlx::query_as(sql)
            .bind(start_date)
            .bind(start_date)
            .bind(&window_mod)
            .bind(start_date)
            .bind(start_date)
            .fetch_all(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows
            .into_iter()
            .filter_map(
                |(
                    id,
                    show_id,
                    show_title,
                    episode_title,
                    season_number,
                    episode_number,
                    air_date,
                    provider_id,
                    provider_name,
                    service_name,
                    poster_url,
                    is_free_to_air,
                )| {
                    let (resolved_pid, resolved_pname, resolved_net) =
                        resolve_streaming_provider_for_subscriptions(
                            &provider_id,
                            &provider_name,
                            &service_name,
                            enabled_providers,
                        )?;
                    Some(RawScheduleDrop {
                        id,
                        show_id,
                        show_title,
                        episode_title,
                        season_number: season_number.max(0) as u32,
                        episode_number: episode_number.max(0) as u32,
                        air_date,
                        air_time: None,
                        provider_id: resolved_pid,
                        provider_name: resolved_pname,
                        network_name: resolved_net,
                        poster_url,
                        is_free_to_air: is_free_to_air == 1,
                    })
                },
            )
            .collect())
    }

    /// Returns enabled-subscription `streaming_upcoming_drops` mapped as `ScheduleItem`s.
    pub(crate) async fn get_streaming_upcoming_schedule_items(
        &self,
    ) -> Result<Vec<ScheduleItem>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let enabled_providers: HashSet<String> =
            sqlx::query_scalar("SELECT provider_id FROM user_subscriptions WHERE is_enabled = 1")
                .fetch_all(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?
                .into_iter()
                .collect();
        if enabled_providers.is_empty() {
            return Ok(Vec::new());
        }

        type Row = (
            String,
            String,
            String,
            i64,
            i64,
            String,
            String,
            String,
            i64,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
        );

        let rows: Vec<Row> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.provider_id,
                p.name as provider_name,
                s.is_free_to_air,
                s.deep_link,
                COALESCE(
                    s.poster_url,
                    (SELECT sh.poster_url FROM shows sh WHERE sh.id = s.show_id)
                ) as poster_url,
                s.service_name,
                COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as show_id
            FROM streaming_upcoming_drops s
            JOIN all_providers p ON s.provider_id = p.id
            WHERE (
                EXISTS (
                  SELECT 1 FROM watchlist w
                  WHERE w.show_id = COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                  )
                )
                OR (
                  CASE
                    WHEN EXISTS (
                      SELECT 1 FROM episodes e
                      WHERE e.show_id = s.show_id
                        AND e.season_number = s.season_number
                        AND e.episode_number = s.episode_number
                    ) THEN EXISTS (
                      SELECT 1 FROM episodes e
                      WHERE e.show_id = s.show_id
                        AND e.season_number = s.season_number
                        AND e.episode_number = s.episode_number
                        AND (e.air_date IS NULL OR e.air_date >= DATE('now', '-540 days'))
                    )
                    ELSE s.show_id IS NULL OR EXISTS (
                      SELECT 1 FROM shows sh
                      WHERE sh.id = s.show_id
                        AND (sh.release_year IS NULL OR sh.release_year >= CAST(strftime('%Y', 'now') AS INTEGER) - 2)
                    )
                  END
                )
              )
              AND NOT EXISTS (
                SELECT 1 FROM user_watch_history wh
                WHERE wh.show_id = COALESCE(
                  s.show_id,
                  (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                )
                  AND wh.season_number = s.season_number
                  AND wh.episode_number = s.episode_number
              )
            ORDER BY s.is_free_to_air DESC, s.air_date ASC, s.show_title ASC
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows
            .into_iter()
            .filter_map(
                |(
                    id,
                    show_title,
                    episode_title,
                    season_number,
                    episode_number,
                    air_date,
                    provider_id,
                    provider_name,
                    is_free_to_air,
                    deep_link,
                    poster_url,
                    service_name,
                    show_id,
                )| {
                    let (resolved_pid, resolved_pname, resolved_net) =
                        resolve_streaming_provider_for_subscriptions(
                            &provider_id,
                            &provider_name,
                            &service_name,
                            &enabled_providers,
                        )?;
                    Some(ScheduleItem {
                        id,
                        show_title,
                        episode_title,
                        season_number: season_number.max(0) as u32,
                        episode_number: episode_number.max(0) as u32,
                        air_date,
                        air_time: String::new(),
                        provider_id: resolved_pid,
                        provider_name: resolved_pname,
                        is_free_to_air: is_free_to_air == 1,
                        deep_link,
                        poster_url,
                        description: None,
                        network_name: resolved_net,
                        show_id,
                    })
                },
            )
            .collect())
    }
}
