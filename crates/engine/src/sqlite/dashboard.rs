use std::collections::HashSet;

use async_trait::async_trait;
use shared::models::{
    DashboardData, EngineError, RawScheduleDrop, TrendingShowCard, UpcomingDropCard, WatchlistEntry,
};
use sqlx::{Pool, Sqlite};

use crate::pure::drops::DropDeduplicator;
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
        let rows: Vec<(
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
            Option<String>,
            i64,
        )> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.show_id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.air_time,
                s.provider_id,
                COALESCE(s.network_name, p.name) as provider_name,
                s.network_name,
                COALESCE(s.poster_url, (
                    SELECT sh.poster_url FROM shows sh
                    WHERE sh.id = s.show_id OR LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title))
                    LIMIT 1
                )) as poster_url,
                s.is_free_to_air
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

        let raw_drops: Vec<RawScheduleDrop> = rows
            .into_iter()
            .map(
                |(
                    id,
                    show_id,
                    show_title,
                    episode_title,
                    season_number,
                    episode_number,
                    air_date,
                    air_time,
                    provider_id,
                    provider_name,
                    network_name,
                    poster_url,
                    is_free_to_air,
                )| {
                    RawScheduleDrop {
                        id,
                        show_id,
                        show_title,
                        episode_title,
                        season_number: season_number as u32,
                        episode_number: episode_number as u32,
                        air_date,
                        air_time: if air_time.trim().is_empty() {
                            None
                        } else {
                            Some(air_time)
                        },
                        provider_id,
                        provider_name,
                        network_name,
                        poster_url,
                        is_free_to_air: is_free_to_air == 1,
                    }
                },
            )
            .collect();

        // 3. Deduplicate across the 14-day window via pure DropDeduplicator
        let mut cards =
            DropDeduplicator::deduplicate_drops(&raw_drops, &enabled_providers, start_date);

        if cards.is_empty() {
            return Ok(cards);
        }

        // 4. Cross-reference with watchlist (Watchlist Cross-Referencer)
        let watchlist_rows: Vec<(String, Option<String>)> = sqlx::query_as(
            r#"
            SELECT w.show_id, s.title
            FROM watchlist w
            LEFT JOIN shows s ON w.show_id = s.id
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let watchlist_ids: HashSet<String> =
            watchlist_rows.iter().map(|(id, _)| id.clone()).collect();
        let watchlist_titles: HashSet<String> = watchlist_rows
            .iter()
            .filter_map(|(_, title)| title.as_ref())
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();

        for card in &mut cards {
            let matches_id = card
                .show_id
                .as_ref()
                .is_some_and(|id| watchlist_ids.contains(id));
            let matches_title = watchlist_titles.contains(&card.show_title.trim().to_lowercase());

            if matches_id || matches_title {
                card.mark_watchlist_priority();
            }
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
        let rows: Vec<(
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
            Option<String>,
            i64,
        )> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.show_id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.air_time,
                s.provider_id,
                COALESCE(s.network_name, p.name) as provider_name,
                s.network_name,
                COALESCE(s.poster_url, (
                    SELECT sh.poster_url FROM shows sh
                    WHERE sh.id = s.show_id OR LOWER(TRIM(sh.title)) = LOWER(TRIM(s.show_title))
                    LIMIT 1
                )) as poster_url,
                s.is_free_to_air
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

        let raw_drops: Vec<RawScheduleDrop> = rows
            .into_iter()
            .map(
                |(
                    id,
                    show_id,
                    show_title,
                    episode_title,
                    season_number,
                    episode_number,
                    air_date,
                    air_time,
                    provider_id,
                    provider_name,
                    network_name,
                    poster_url,
                    is_free_to_air,
                )| {
                    RawScheduleDrop {
                        id,
                        show_id,
                        show_title,
                        episode_title,
                        season_number: season_number as u32,
                        episode_number: episode_number as u32,
                        air_date,
                        air_time: if air_time.trim().is_empty() {
                            None
                        } else {
                            Some(air_time)
                        },
                        provider_id,
                        provider_name,
                        network_name,
                        poster_url,
                        is_free_to_air: is_free_to_air == 1,
                    }
                },
            )
            .collect();

        // 3. Deduplicate across the 30-day window via pure DropDeduplicator
        let mut cards = DropDeduplicator::deduplicate_drops_in_window(
            &raw_drops,
            &enabled_providers,
            start_date,
            30,
        );

        if cards.is_empty() {
            return Ok(cards);
        }

        // 4. Cross-reference with watchlist
        let watchlist_rows: Vec<(String, Option<String>)> = sqlx::query_as(
            r#"
            SELECT w.show_id, s.title
            FROM watchlist w
            LEFT JOIN shows s ON w.show_id = s.id
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let watchlist_ids: HashSet<String> =
            watchlist_rows.iter().map(|(id, _)| id.clone()).collect();
        let watchlist_titles: HashSet<String> = watchlist_rows
            .iter()
            .filter_map(|(_, title)| title.as_ref())
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();

        for card in &mut cards {
            let matches_id = card
                .show_id
                .as_ref()
                .is_some_and(|id| watchlist_ids.contains(id));
            let matches_title = watchlist_titles.contains(&card.show_title.trim().to_lowercase());

            if matches_id || matches_title {
                card.mark_watchlist_priority();
            }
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

        if !cached_rows.is_empty() {
            let mut cards = Vec::new();
            for (id, title, poster_url, backdrop_url, provider_ids_json, popularity, overview) in
                cached_rows
            {
                let provider_ids: Vec<String> =
                    serde_json::from_str(&provider_ids_json).unwrap_or_default();
                if provider_ids.iter().any(|p| enabled_providers.contains(p)) {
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
            let provider_ids: Vec<String> =
                serde_json::from_str(&provider_ids_json).unwrap_or_default();
            if provider_ids.iter().any(|p| enabled_providers.contains(p)) {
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
                e.progress.watched_episodes > 0
                    && e.progress.up_next.is_some()
                    && !e.progress.is_completed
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
