use std::collections::HashSet;

use async_trait::async_trait;
use shared::models::{
    DashboardData, EngineError, RawScheduleDrop, TrendingShowCard, UpcomingDropCard, WatchlistEntry,
};
use sqlx::{Pool, Sqlite};

use crate::pure::drops::DropDeduplicator;
use crate::sqlite::dashboard_mapping::{
    cross_reference_watchlist, map_candidate_episode_row, map_schedule_drop_row,
    CandidateEpisodeRow, ScheduleDropRow,
};
use crate::sqlite::SqliteEngine;
use crate::traits::{DashboardStore, WatchlistStore};

impl SqliteEngine {
    async fn acquire_dashboard_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }
}

#[async_trait]
impl DashboardStore for SqliteEngine {
    async fn get_upcoming_drops(&self) -> Result<Vec<UpcomingDropCard>, EngineError> {
        let pool = self.acquire_dashboard_pool().await?;
        let (today,): (String,) = sqlx::query_as("SELECT DATE('now')")
            .fetch_one(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        self.get_upcoming_drops_from(&today).await
    }

    async fn get_upcoming_drops_from(
        &self,
        start_date: &str,
    ) -> Result<Vec<UpcomingDropCard>, EngineError> {
        let pool = self.acquire_dashboard_pool().await?;

        // 1. Fetch enabled subscription provider IDs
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

        // 2. Query schedule items joined with providers and user_subscriptions within lookahead window
        let rows: Vec<ScheduleDropRow> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1),
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.original_title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as show_id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.air_time,
                s.provider_id,
                COALESCE(s.network_name, p.name) as provider_name,
                s.network_name,
                COALESCE(
                    s.poster_url,
                    (SELECT sh.poster_url FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.poster_url FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as poster_url,
                s.is_free_to_air,
                COALESCE(
                    (SELECT sh.origin_country FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.origin_country FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as origin_country,
                COALESCE(
                    (SELECT sh.original_network FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.original_network FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as original_network
            FROM schedule_items s
            JOIN all_providers p ON s.provider_id = p.id
            JOIN user_subscriptions u ON s.provider_id = u.provider_id
            WHERE u.is_enabled = 1
              AND s.air_date >= ?
              AND s.air_date <= DATE(?, '+14 days')
            ORDER BY
                s.air_date ASC,
                s.air_time ASC,
                s.show_title ASC
            "#,
        )
        .bind(start_date)
        .bind(start_date)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        // 3. Query candidate episodes from episodes table evaluated against RegionalAirDateValidator
        let candidate_rows: Vec<CandidateEpisodeRow> = sqlx::query_as(
            r#"
            SELECT
                e.rowid,
                e.show_id,
                sh.title as show_title,
                e.name as episode_title,
                e.season_number,
                e.episode_number,
                e.air_date,
                sh.origin_country,
                sh.original_network,
                sh.provider_ids,
                sh.poster_url,
                EXISTS (
                    SELECT 1 FROM schedule_items si
                    WHERE si.season_number = e.season_number
                      AND si.episode_number = e.episode_number
                      AND (si.show_id = e.show_id OR (si.show_id IS NULL AND LOWER(TRIM(si.show_title)) = LOWER(TRIM(sh.title))))
                ) OR EXISTS (
                    SELECT 1 FROM streaming_upcoming_drops sd
                    WHERE sd.season_number = e.season_number
                      AND sd.episode_number = e.episode_number
                      AND (sd.show_id = e.show_id OR (sd.show_id IS NULL AND LOWER(TRIM(sd.show_title)) = LOWER(TRIM(sh.title))))
                ) as has_uk_schedule
            FROM episodes e
            JOIN shows sh ON e.show_id = sh.id
            WHERE e.air_date >= ?
              AND e.air_date <= DATE(?, '+14 days')
            "#,
        )
        .bind(start_date)
        .bind(start_date)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let mut raw_drops: Vec<RawScheduleDrop> =
            rows.into_iter().filter_map(map_schedule_drop_row).collect();
        let candidate_drops: Vec<RawScheduleDrop> = candidate_rows
            .into_iter()
            .filter_map(|r| map_candidate_episode_row(r, &enabled_providers))
            .collect();
        raw_drops.extend(candidate_drops);
        if let Ok(epg_drops) = self
            .get_verified_epg_dashboard_drops(start_date, 14, false, &enabled_providers)
            .await
        {
            raw_drops.extend(epg_drops);
        }
        if let Ok(streaming_drops) = self
            .get_streaming_upcoming_dashboard_drops(start_date, 14, false, &enabled_providers)
            .await
        {
            raw_drops.extend(streaming_drops);
        }

        if !raw_drops.is_empty() {
            let watched = self.load_watched_episodes_set().await;
            let ignored = self.load_ignored_filter().await;
            if !watched.is_empty() || !ignored.is_empty() {
                raw_drops.retain(|d| {
                    let is_watched = d.season_number > 0
                        && d.episode_number > 0
                        && d.show_id.as_deref().is_some_and(|sid| {
                            watched.contains(&(sid.to_string(), d.season_number, d.episode_number))
                        });
                    !is_watched && !ignored.is_ignored(d.show_id.as_deref(), &d.show_title)
                });
            }
        }

        // 4. Deduplicate across the 14-day window via pure DropDeduplicator
        let mut cards =
            DropDeduplicator::deduplicate_drops(&raw_drops, &enabled_providers, start_date);

        if !cards.is_empty() {
            cross_reference_watchlist(&pool, &mut cards).await?;
        }

        Ok(cards)
    }

    async fn get_upcoming_premieres(&self) -> Result<Vec<UpcomingDropCard>, EngineError> {
        let pool = self.acquire_dashboard_pool().await?;
        let (today,): (String,) = sqlx::query_as("SELECT DATE('now')")
            .fetch_one(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        self.get_upcoming_premieres_from(&today).await
    }

    async fn get_upcoming_premieres_from(
        &self,
        start_date: &str,
    ) -> Result<Vec<UpcomingDropCard>, EngineError> {
        let pool = self.acquire_dashboard_pool().await?;

        // 1. Fetch enabled subscription provider IDs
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

        // 2. Query schedule items for S1E1 drops within 30 days
        let rows: Vec<ScheduleDropRow> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                COALESCE(
                    s.show_id,
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1),
                    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.original_title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as show_id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.air_time,
                s.provider_id,
                COALESCE(s.network_name, p.name) as provider_name,
                s.network_name,
                COALESCE(
                    s.poster_url,
                    (SELECT sh.poster_url FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.poster_url FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as poster_url,
                s.is_free_to_air,
                COALESCE(
                    (SELECT sh.origin_country FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.origin_country FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as origin_country,
                COALESCE(
                    (SELECT sh.original_network FROM shows sh WHERE sh.id = s.show_id),
                    (SELECT sh.original_network FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title)) LIMIT 1)
                ) as original_network
            FROM schedule_items s
            JOIN all_providers p ON s.provider_id = p.id
            JOIN user_subscriptions u ON s.provider_id = u.provider_id
            WHERE u.is_enabled = 1
              AND s.season_number = 1
              AND s.episode_number = 1
              AND s.air_date >= ?
              AND s.air_date <= DATE(?, '+30 days')
            ORDER BY
                s.air_date ASC,
                s.air_time ASC,
                s.show_title ASC
            "#,
        )
        .bind(start_date)
        .bind(start_date)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        // 3. Query candidate S1E1 episodes from episodes table evaluated against RegionalAirDateValidator
        let candidate_rows: Vec<CandidateEpisodeRow> = sqlx::query_as(
            r#"
            SELECT
                e.rowid,
                e.show_id,
                sh.title as show_title,
                e.name as episode_title,
                e.season_number,
                e.episode_number,
                e.air_date,
                sh.origin_country,
                sh.original_network,
                sh.provider_ids,
                sh.poster_url,
                EXISTS (
                    SELECT 1 FROM schedule_items si
                    WHERE si.season_number = 1
                      AND si.episode_number = 1
                      AND (si.show_id = e.show_id OR (si.show_id IS NULL AND LOWER(TRIM(si.show_title)) = LOWER(TRIM(sh.title))))
                ) OR EXISTS (
                    SELECT 1 FROM streaming_upcoming_drops sd
                    WHERE sd.season_number = 1
                      AND sd.episode_number = 1
                      AND (sd.show_id = e.show_id OR (sd.show_id IS NULL AND LOWER(TRIM(sd.show_title)) = LOWER(TRIM(sh.title))))
                ) as has_uk_schedule
            FROM episodes e
            JOIN shows sh ON e.show_id = sh.id
            WHERE e.season_number = 1
              AND e.episode_number = 1
              AND e.air_date >= ?
              AND e.air_date <= DATE(?, '+30 days')
            "#,
        )
        .bind(start_date)
        .bind(start_date)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let mut raw_drops: Vec<RawScheduleDrop> =
            rows.into_iter().filter_map(map_schedule_drop_row).collect();
        let candidate_drops: Vec<RawScheduleDrop> = candidate_rows
            .into_iter()
            .filter_map(|r| map_candidate_episode_row(r, &enabled_providers))
            .collect();
        raw_drops.extend(candidate_drops);
        if let Ok(epg_drops) = self
            .get_verified_epg_dashboard_drops(start_date, 30, true, &enabled_providers)
            .await
        {
            raw_drops.extend(epg_drops);
        }
        if let Ok(streaming_drops) = self
            .get_streaming_upcoming_dashboard_drops(start_date, 30, true, &enabled_providers)
            .await
        {
            raw_drops.extend(streaming_drops);
        }

        if !raw_drops.is_empty() {
            let watched = self.load_watched_episodes_set().await;
            let ignored = self.load_ignored_filter().await;
            if !watched.is_empty() || !ignored.is_empty() {
                raw_drops.retain(|d| {
                    let is_watched = d.season_number > 0
                        && d.episode_number > 0
                        && d.show_id.as_deref().is_some_and(|sid| {
                            watched.contains(&(sid.to_string(), d.season_number, d.episode_number))
                        });
                    !is_watched && !ignored.is_ignored(d.show_id.as_deref(), &d.show_title)
                });
            }
        }

        // 4. Deduplicate across the 30-day window via pure DropDeduplicator
        let mut cards = DropDeduplicator::deduplicate_drops_in_window(
            &raw_drops,
            &enabled_providers,
            start_date,
            30,
        );

        if !cards.is_empty() {
            cross_reference_watchlist(&pool, &mut cards).await?;
        }

        Ok(cards)
    }

    async fn get_trending_shows(&self) -> Result<Vec<TrendingShowCard>, EngineError> {
        let pool = self.acquire_dashboard_pool().await?;

        // 1. Fetch enabled subscription provider IDs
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

        // 2. Fetch watchlist show IDs for in_watchlist flag
        let watchlist_ids: HashSet<String> = sqlx::query_scalar("SELECT show_id FROM watchlist")
            .fetch_all(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?
            .into_iter()
            .collect();

        // 3. Query trending_shows cache table
        let cached_rows: Vec<(
            String,
            String,
            Option<String>,
            Option<String>,
            String,
            Option<f64>,
            Option<String>,
        )> = sqlx::query_as(
            r#"
            SELECT id, title, poster_url, backdrop_url, provider_ids, popularity, overview
            FROM trending_shows
            ORDER BY rank ASC
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let ignored = self.load_ignored_filter().await;

        if !cached_rows.is_empty() {
            let mut cards = Vec::new();
            for (id, title, poster_url, backdrop_url, provider_ids_json, popularity, overview) in
                cached_rows
            {
                if ignored.is_ignored(Some(&id), &title) {
                    continue;
                }
                let provider_ids: Vec<String> =
                    serde_json::from_str(&provider_ids_json).unwrap_or_default();
                if provider_ids
                    .iter()
                    .any(|p| shared::models::matches_subscription(p, &enabled_providers))
                {
                    let in_watchlist = watchlist_ids.contains(&id);
                    cards.push(TrendingShowCard {
                        id,
                        title,
                        poster_url,
                        backdrop_url,
                        provider_ids,
                        popularity,
                        overview,
                        in_watchlist,
                    });
                }
            }
            return Ok(cards);
        }

        // 4. Fallback: Query shows table ordered by popularity descending
        let show_rows: Vec<(
            String,
            String,
            Option<String>,
            Option<String>,
            String,
            Option<f64>,
            Option<String>,
        )> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.title,
                s.poster_url,
                d.backdrop_url,
                s.provider_ids,
                s.popularity,
                s.overview
            FROM shows s
            LEFT JOIN show_details d ON s.id = d.show_id
            WHERE s.popularity IS NOT NULL AND s.popularity > 0
            ORDER BY s.popularity DESC
            LIMIT 50
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let mut cards = Vec::new();
        for (id, title, poster_url, backdrop_url, provider_ids_json, popularity, overview) in
            show_rows
        {
            if ignored.is_ignored(Some(&id), &title) {
                continue;
            }
            let provider_ids: Vec<String> =
                serde_json::from_str(&provider_ids_json).unwrap_or_default();
            if provider_ids
                .iter()
                .any(|p| shared::models::matches_subscription(p, &enabled_providers))
            {
                let in_watchlist = watchlist_ids.contains(&id);
                cards.push(TrendingShowCard {
                    id,
                    title,
                    poster_url,
                    backdrop_url,
                    provider_ids,
                    popularity,
                    overview,
                    in_watchlist,
                });
            }
        }

        Ok(cards)
    }

    async fn get_continue_watching(&self) -> Result<Vec<WatchlistEntry>, EngineError> {
        let watchlist_entries = self.get_watchlist().await?;
        let active: Vec<WatchlistEntry> = watchlist_entries
            .into_iter()
            .filter(|e| {
                e.availability
                    .as_ref()
                    .map(|a| a.is_up_next_ready())
                    .unwrap_or_else(|| {
                        e.progress.watched_episodes > 0
                            && e.progress.up_next.is_some()
                            && !e.progress.is_completed
                    })
            })
            .collect();
        Ok(active)
    }

    async fn get_dashboard_data(&self) -> Result<DashboardData, EngineError> {
        let pool = self.acquire_dashboard_pool().await?;
        let (today,): (String,) = sqlx::query_as("SELECT DATE('now')")
            .fetch_one(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        self.get_dashboard_data_from(&today).await
    }

    async fn get_dashboard_data_from(
        &self,
        start_date: &str,
    ) -> Result<DashboardData, EngineError> {
        let upcoming_drops = self.get_upcoming_drops_from(start_date).await?;
        let premieres = self.get_upcoming_premieres_from(start_date).await?;
        let trending_shows = self.get_trending_shows().await?;
        let continue_watching = self.get_continue_watching().await?;

        Ok(DashboardData {
            upcoming_drops,
            premieres,
            trending_shows,
            continue_watching: continue_watching.clone(),
            up_next: continue_watching,
        })
    }
}
