use std::collections::HashSet;

use async_trait::async_trait;
use shared::models::{
    DashboardData, EngineError, RawScheduleDrop, TrendingShowCard, UpcomingDropCard, WatchlistEntry,
};
use sqlx::{Pool, Sqlite};

use crate::pure::drops::DropDeduplicator;
use crate::sqlite::dashboard_mapping::{
    apply_watchlist_priority, map_candidate_episode_row, map_schedule_drop_row,
    CandidateEpisodeRow, ScheduleDropRow,
};
use crate::sqlite::ignored::IgnoredShowFilter;
use crate::sqlite::SqliteEngine;
use crate::traits::{DashboardStore, WatchlistStore};

type TrendingRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    Option<f64>,
    Option<String>,
);

impl SqliteEngine {
    async fn acquire_dashboard_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }

    async fn load_enabled_providers(pool: &Pool<Sqlite>) -> Result<HashSet<String>, EngineError> {
        let rows: Vec<String> =
            sqlx::query_scalar("SELECT provider_id FROM user_subscriptions WHERE is_enabled = 1")
                .fetch_all(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(rows.into_iter().collect())
    }

    async fn load_watchlist_refs(
        pool: &Pool<Sqlite>,
    ) -> Result<(HashSet<String>, HashSet<String>), EngineError> {
        let watchlist_rows: Vec<(String, Option<String>)> = sqlx::query_as(
            r#"
            SELECT w.show_id, s.title
            FROM watchlist w
            LEFT JOIN shows s ON w.show_id = s.id
            "#,
        )
        .fetch_all(pool)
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

        Ok((watchlist_ids, watchlist_titles))
    }

    async fn query_schedule_drops(
        pool: &Pool<Sqlite>,
        start_date: &str,
        window_days: u32,
        premieres_only: bool,
    ) -> Result<Vec<RawScheduleDrop>, EngineError> {
        let window_mod = format!("+{window_days} days");
        let sql = if premieres_only {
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
              AND s.air_date <= DATE(?, ?)
            ORDER BY
                s.air_date ASC,
                s.air_time ASC,
                s.show_title ASC
            "#
        } else {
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
              AND s.air_date <= DATE(?, ?)
            ORDER BY
                s.air_date ASC,
                s.air_time ASC,
                s.show_title ASC
            "#
        };

        let rows: Vec<ScheduleDropRow> = sqlx::query_as(sql)
            .bind(start_date)
            .bind(start_date)
            .bind(&window_mod)
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows.into_iter().filter_map(map_schedule_drop_row).collect())
    }

    async fn query_candidate_episode_drops(
        pool: &Pool<Sqlite>,
        start_date: &str,
        window_days: u32,
        premieres_only: bool,
        enabled_providers: &HashSet<String>,
    ) -> Result<Vec<RawScheduleDrop>, EngineError> {
        let window_mod = format!("+{window_days} days");
        let sql = if premieres_only {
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
              AND e.air_date <= DATE(?, ?)
            "#
        } else {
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
              AND e.air_date <= DATE(?, ?)
            "#
        };

        let candidate_rows: Vec<CandidateEpisodeRow> = sqlx::query_as(sql)
            .bind(start_date)
            .bind(start_date)
            .bind(&window_mod)
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(candidate_rows
            .into_iter()
            .filter_map(|r| map_candidate_episode_row(r, enabled_providers))
            .collect())
    }

    async fn query_trending_rows(pool: &Pool<Sqlite>) -> Result<Vec<TrendingRow>, EngineError> {
        let cached_rows: Vec<TrendingRow> = sqlx::query_as(
            r#"
            SELECT id, title, poster_url, backdrop_url, provider_ids, popularity, overview
            FROM trending_shows
            ORDER BY rank ASC
            "#,
        )
        .fetch_all(pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        if !cached_rows.is_empty() {
            return Ok(cached_rows);
        }

        let show_rows: Vec<TrendingRow> = sqlx::query_as(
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
        .fetch_all(pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(show_rows)
    }

    fn build_trending_cards(
        rows: Vec<TrendingRow>,
        enabled_providers: &HashSet<String>,
        watchlist_ids: &HashSet<String>,
        ignored: &IgnoredShowFilter,
    ) -> Vec<TrendingShowCard> {
        let mut cards = Vec::new();
        for (id, title, poster_url, backdrop_url, provider_ids_json, popularity, overview) in rows {
            if ignored.is_ignored(Some(&id), &title) {
                continue;
            }
            let provider_ids: Vec<String> =
                serde_json::from_str(&provider_ids_json).unwrap_or_default();
            if provider_ids
                .iter()
                .any(|p| shared::models::matches_subscription(p, enabled_providers))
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
        cards
    }

    #[allow(clippy::too_many_arguments)]
    fn finalize_drops(
        mut raw_drops: Vec<RawScheduleDrop>,
        enabled_providers: &HashSet<String>,
        start_date: &str,
        window_days: u32,
        watched: &HashSet<(String, u32, u32)>,
        ignored: &IgnoredShowFilter,
        watchlist_ids: &HashSet<String>,
        watchlist_titles: &HashSet<String>,
    ) -> Vec<UpcomingDropCard> {
        if !raw_drops.is_empty() && (!watched.is_empty() || !ignored.is_empty()) {
            raw_drops.retain(|d| {
                let is_watched = d.season_number > 0
                    && d.episode_number > 0
                    && d.show_id.as_deref().is_some_and(|sid| {
                        watched.contains(&(sid.to_string(), d.season_number, d.episode_number))
                    });
                !is_watched && !ignored.is_ignored(d.show_id.as_deref(), &d.show_title)
            });
        }

        let mut cards = DropDeduplicator::deduplicate_drops_in_window(
            &raw_drops,
            enabled_providers,
            start_date,
            window_days,
        );

        if !cards.is_empty() {
            apply_watchlist_priority(&mut cards, watchlist_ids, watchlist_titles);
        }

        cards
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
        let enabled_providers = Self::load_enabled_providers(&pool).await?;

        if enabled_providers.is_empty() {
            return Ok(Vec::new());
        }

        let (mut raw_drops, candidate_drops) = tokio::try_join!(
            Self::query_schedule_drops(&pool, start_date, 14, false),
            Self::query_candidate_episode_drops(&pool, start_date, 14, false, &enabled_providers),
        )?;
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

        let watched = if raw_drops.is_empty() {
            HashSet::new()
        } else {
            self.load_watched_episodes_set().await
        };
        let ignored = if raw_drops.is_empty() {
            IgnoredShowFilter::default()
        } else {
            self.load_ignored_filter().await
        };

        let mut cards = DropDeduplicator::deduplicate_drops_in_window(
            &{
                if !raw_drops.is_empty() && (!watched.is_empty() || !ignored.is_empty()) {
                    raw_drops.retain(|d| {
                        let is_watched = d.season_number > 0
                            && d.episode_number > 0
                            && d.show_id.as_deref().is_some_and(|sid| {
                                watched.contains(&(
                                    sid.to_string(),
                                    d.season_number,
                                    d.episode_number,
                                ))
                            });
                        !is_watched && !ignored.is_ignored(d.show_id.as_deref(), &d.show_title)
                    });
                }
                raw_drops
            },
            &enabled_providers,
            start_date,
            14,
        );

        if !cards.is_empty() {
            let (watchlist_ids, watchlist_titles) = Self::load_watchlist_refs(&pool).await?;
            apply_watchlist_priority(&mut cards, &watchlist_ids, &watchlist_titles);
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
        let enabled_providers = Self::load_enabled_providers(&pool).await?;

        if enabled_providers.is_empty() {
            return Ok(Vec::new());
        }

        let (mut raw_drops, candidate_drops) = tokio::try_join!(
            Self::query_schedule_drops(&pool, start_date, 30, true),
            Self::query_candidate_episode_drops(&pool, start_date, 30, true, &enabled_providers),
        )?;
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

        let watched = if raw_drops.is_empty() {
            HashSet::new()
        } else {
            self.load_watched_episodes_set().await
        };
        let ignored = if raw_drops.is_empty() {
            IgnoredShowFilter::default()
        } else {
            self.load_ignored_filter().await
        };

        if !raw_drops.is_empty() && (!watched.is_empty() || !ignored.is_empty()) {
            raw_drops.retain(|d| {
                let is_watched = d.season_number > 0
                    && d.episode_number > 0
                    && d.show_id.as_deref().is_some_and(|sid| {
                        watched.contains(&(sid.to_string(), d.season_number, d.episode_number))
                    });
                !is_watched && !ignored.is_ignored(d.show_id.as_deref(), &d.show_title)
            });
        }

        let mut cards = DropDeduplicator::deduplicate_drops_in_window(
            &raw_drops,
            &enabled_providers,
            start_date,
            30,
        );

        if !cards.is_empty() {
            let (watchlist_ids, watchlist_titles) = Self::load_watchlist_refs(&pool).await?;
            apply_watchlist_priority(&mut cards, &watchlist_ids, &watchlist_titles);
        }

        Ok(cards)
    }

    async fn get_trending_shows(&self) -> Result<Vec<TrendingShowCard>, EngineError> {
        let pool = self.acquire_dashboard_pool().await?;
        let enabled_providers = Self::load_enabled_providers(&pool).await?;

        if enabled_providers.is_empty() {
            return Ok(Vec::new());
        }

        let watchlist_ids: HashSet<String> = sqlx::query_scalar("SELECT show_id FROM watchlist")
            .fetch_all(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?
            .into_iter()
            .collect();

        let rows = Self::query_trending_rows(&pool).await?;
        let ignored = self.load_ignored_filter().await;

        Ok(Self::build_trending_cards(
            rows,
            &enabled_providers,
            &watchlist_ids,
            &ignored,
        ))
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
        let pool = self.acquire_dashboard_pool().await?;
        let enabled_providers = Self::load_enabled_providers(&pool).await?;

        if enabled_providers.is_empty() {
            let continue_watching = self.get_continue_watching().await?;
            return Ok(DashboardData {
                upcoming_drops: Vec::new(),
                premieres: Vec::new(),
                trending_shows: Vec::new(),
                continue_watching: continue_watching.clone(),
                up_next: continue_watching,
            });
        }

        let epg_fut = async {
            Ok::<Vec<RawScheduleDrop>, EngineError>(
                self.get_verified_epg_dashboard_drops(start_date, 30, false, &enabled_providers)
                    .await
                    .unwrap_or_default(),
            )
        };
        let streaming_fut = async {
            Ok::<Vec<RawScheduleDrop>, EngineError>(
                self.get_streaming_upcoming_dashboard_drops(
                    start_date,
                    30,
                    false,
                    &enabled_providers,
                )
                .await
                .unwrap_or_default(),
            )
        };
        let watched_fut = async { Ok::<_, EngineError>(self.load_watched_episodes_set().await) };
        let ignored_fut = async { Ok::<_, EngineError>(self.load_ignored_filter().await) };

        let (
            mut raw_drops_14,
            cand_14,
            mut raw_premieres_30,
            cand_30_prem,
            epg_30,
            streaming_30,
            watched,
            ignored,
            (watchlist_ids, watchlist_titles),
            trending_rows,
            continue_watching,
        ) = tokio::try_join!(
            Self::query_schedule_drops(&pool, start_date, 14, false),
            Self::query_candidate_episode_drops(&pool, start_date, 14, false, &enabled_providers),
            Self::query_schedule_drops(&pool, start_date, 30, true),
            Self::query_candidate_episode_drops(&pool, start_date, 30, true, &enabled_providers),
            epg_fut,
            streaming_fut,
            watched_fut,
            ignored_fut,
            Self::load_watchlist_refs(&pool),
            Self::query_trending_rows(&pool),
            self.get_continue_watching(),
        )?;

        raw_drops_14.extend(cand_14);
        raw_drops_14.extend(epg_30.iter().cloned());
        raw_drops_14.extend(streaming_30.iter().cloned());

        raw_premieres_30.extend(cand_30_prem);
        raw_premieres_30.extend(
            epg_30
                .into_iter()
                .filter(|d| d.season_number == 1 && d.episode_number == 1),
        );
        raw_premieres_30.extend(
            streaming_30
                .into_iter()
                .filter(|d| d.season_number == 1 && d.episode_number == 1),
        );

        let upcoming_drops = Self::finalize_drops(
            raw_drops_14,
            &enabled_providers,
            start_date,
            14,
            &watched,
            &ignored,
            &watchlist_ids,
            &watchlist_titles,
        );
        let premieres = Self::finalize_drops(
            raw_premieres_30,
            &enabled_providers,
            start_date,
            30,
            &watched,
            &ignored,
            &watchlist_ids,
            &watchlist_titles,
        );
        let trending_shows =
            Self::build_trending_cards(trending_rows, &enabled_providers, &watchlist_ids, &ignored);

        Ok(DashboardData {
            upcoming_drops,
            premieres,
            trending_shows,
            continue_watching: continue_watching.clone(),
            up_next: continue_watching,
        })
    }
}
