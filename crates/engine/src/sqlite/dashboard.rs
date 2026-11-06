use std::collections::HashSet;

use async_trait::async_trait;
use shared::models::{EngineError, RawScheduleDrop, UpcomingDropCard};
use sqlx::{Pool, Sqlite};

use crate::pure::drops::DropDeduplicator;
use crate::sqlite::SqliteEngine;
use crate::traits::DashboardStore;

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
                card.in_watchlist = true;
                card.is_priority = true;
                card.watchlist_priority = true;
            }
        }

        Ok(cards)
    }
}
