use async_trait::async_trait;
use shared::models::{
    EngineError, EpisodeRecord, NextEpisodeAirInfo, ProviderDeepLink, RichShowDetail,
    SeasonSummary, TrailerMetadata,
};
use sqlx::{Pool, Sqlite, SqliteConnection};
use std::collections::HashSet;

use crate::sqlite::details_mapping::{
    parse_next_episode, upsert_show_videos_and_providers, ShowDetailRow,
};
use crate::sqlite::SqliteEngine;
use crate::traits::ShowDetailStore;

impl SqliteEngine {
    async fn acquire_details_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }
}

async fn upsert_show_base_and_details(
    conn: &mut SqliteConnection,
    detail: &RichShowDetail,
) -> Result<(), EngineError> {
    let title = if detail.title.trim().is_empty() {
        &detail.id
    } else {
        &detail.title
    };
    let mut effective_provider_ids: Vec<String> = if !detail.provider_ids.is_empty() {
        detail.provider_ids.clone()
    } else {
        detail
            .provider_links
            .iter()
            .map(|l| l.provider_id.clone())
            .collect()
    };
    if effective_provider_ids.is_empty() {
        if let Some(net) = detail.original_network.as_deref() {
            if let Some(inferred) = shared::models::infer_uk_provider_from_network(
                net,
                detail.origin_country.as_deref(),
            ) {
                effective_provider_ids.push(inferred.to_string());
            }
        }
    }
    let provider_ids_json = serde_json::to_string(&effective_provider_ids)
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
    let genres_json = serde_json::to_string(&detail.genres)
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
    let next_ep_json = detail
        .next_episode_to_air
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    sqlx::query(
        r#"INSERT INTO shows (
            id, title, original_title, origin_country, original_network, release_year, overview, poster_url, provider_ids, popularity,
            imdb_id, tvdb_id, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
        ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            original_title = COALESCE(excluded.original_title, shows.original_title),
            origin_country = COALESCE(excluded.origin_country, shows.origin_country),
            original_network = COALESCE(excluded.original_network, shows.original_network),
            release_year = COALESCE(excluded.release_year, shows.release_year),
            overview = COALESCE(excluded.overview, shows.overview),
            poster_url = COALESCE(excluded.poster_url, shows.poster_url),
            provider_ids = excluded.provider_ids,
            popularity = COALESCE(excluded.popularity, shows.popularity),
            imdb_id = COALESCE(excluded.imdb_id, shows.imdb_id),
            tvdb_id = COALESCE(excluded.tvdb_id, shows.tvdb_id),
            updated_at = CURRENT_TIMESTAMP"#,
    )
    .bind(&detail.id)
    .bind(title)
    .bind(&detail.original_title)
    .bind(&detail.origin_country)
    .bind(&detail.original_network)
    .bind(detail.release_year.map(|y| y as i64))
    .bind(&detail.overview)
    .bind(&detail.poster_url)
    .bind(&provider_ids_json)
    .bind(detail.popularity)
    .bind(&detail.imdb_id)
    .bind(&detail.tvdb_id)
    .execute(&mut *conn)
    .await
    .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    let next_season = detail
        .next_episode_to_air
        .as_ref()
        .map(|n| n.season_number as i64);
    let next_number = detail
        .next_episode_to_air
        .as_ref()
        .map(|n| n.episode_number as i64);
    let next_name = detail.next_episode_to_air.as_ref().map(|n| n.name.as_str());
    let next_air_date = detail
        .next_episode_to_air
        .as_ref()
        .map(|n| n.air_date.as_str());

    sqlx::query(
        r#"INSERT INTO show_details (
            show_id, original_title, origin_country, original_network, backdrop_url, tagline, status, bbfc_rating, genres,
            episode_run_time, vote_average, next_episode_to_air,
            next_episode_season, next_episode_number, next_episode_name, next_episode_air_date,
            updated_at
        ) VALUES (
            ?, ?, ?, ?, ?,
            ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP
        )
        ON CONFLICT(show_id) DO UPDATE SET
            original_title = excluded.original_title,
            origin_country = excluded.origin_country,
            original_network = excluded.original_network,
            backdrop_url = excluded.backdrop_url,
            tagline = excluded.tagline,
            status = excluded.status,
            bbfc_rating = excluded.bbfc_rating,
            genres = excluded.genres,
            episode_run_time = excluded.episode_run_time,
            vote_average = excluded.vote_average,
            next_episode_to_air = excluded.next_episode_to_air,
            next_episode_season = excluded.next_episode_season,
            next_episode_number = excluded.next_episode_number,
            next_episode_name = excluded.next_episode_name,
            next_episode_air_date = excluded.next_episode_air_date,
            updated_at = CURRENT_TIMESTAMP"#,
    )
    .bind(&detail.id)
    .bind(&detail.original_title)
    .bind(&detail.origin_country)
    .bind(&detail.original_network)
    .bind(&detail.backdrop_url)
    .bind(&detail.tagline)
    .bind(&detail.status)
    .bind(&detail.bbfc_rating)
    .bind(&genres_json)
    .bind(detail.episode_run_time.map(|r| r as i64))
    .bind(detail.vote_average)
    .bind(&next_ep_json)
    .bind(next_season)
    .bind(next_number)
    .bind(next_name)
    .bind(next_air_date)
    .execute(&mut *conn)
    .await
    .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    Ok(())
}

async fn upsert_seasons_and_episodes(
    conn: &mut SqliteConnection,
    show_id: &str,
    seasons: &[SeasonSummary],
    episodes: &[EpisodeRecord],
) -> Result<(), EngineError> {
    let mut known_seasons = HashSet::with_capacity(seasons.len());
    for season in seasons {
        known_seasons.insert(season.season_number);
    }

    if !seasons.is_empty() {
        for chunk in seasons.chunks(200) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT INTO seasons (show_id, season_number, episode_count, name, poster_url, overview) ",
            );
            qb.push_values(chunk, |mut b, season| {
                b.push_bind(show_id)
                    .push_bind(season.season_number as i64)
                    .push_bind(season.episode_count as i64)
                    .push_bind(&season.name)
                    .push_bind(&season.poster_url)
                    .push_bind(&season.overview);
            });
            qb.push(
                " ON CONFLICT(show_id, season_number) DO UPDATE SET \
                  episode_count = excluded.episode_count, \
                  name = excluded.name, \
                  poster_url = COALESCE(excluded.poster_url, seasons.poster_url), \
                  overview = COALESCE(excluded.overview, seasons.overview)",
            );
            qb.build()
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }
    }

    let mut missing_seasons = Vec::new();
    for episode in episodes {
        if known_seasons.insert(episode.season_number) {
            let count = episodes
                .iter()
                .filter(|ep| ep.season_number == episode.season_number)
                .count() as i64;
            missing_seasons.push((
                episode.season_number,
                count,
                format!("Season {}", episode.season_number),
            ));
        }
    }

    if !missing_seasons.is_empty() {
        for chunk in missing_seasons.chunks(200) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT INTO seasons (show_id, season_number, episode_count, name) ",
            );
            qb.push_values(chunk, |mut b, (season_number, count, name)| {
                b.push_bind(show_id)
                    .push_bind(*season_number as i64)
                    .push_bind(*count)
                    .push_bind(name);
            });
            qb.push(" ON CONFLICT(show_id, season_number) DO NOTHING");
            qb.build()
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }
    }

    if !episodes.is_empty() {
        for chunk in episodes.chunks(200) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT INTO episodes (show_id, season_number, episode_number, name, air_date, overview, still_path, runtime) ",
            );
            qb.push_values(chunk, |mut b, episode| {
                b.push_bind(show_id)
                    .push_bind(episode.season_number as i64)
                    .push_bind(episode.episode_number as i64)
                    .push_bind(&episode.name)
                    .push_bind(&episode.air_date)
                    .push_bind(&episode.overview)
                    .push_bind(&episode.still_path)
                    .push_bind(episode.runtime.map(|r| r as i64));
            });
            qb.push(
                " ON CONFLICT(show_id, season_number, episode_number) DO UPDATE SET \
                  name = excluded.name, \
                  air_date = excluded.air_date, \
                  overview = excluded.overview, \
                  still_path = COALESCE(excluded.still_path, episodes.still_path), \
                  runtime = COALESCE(excluded.runtime, episodes.runtime)",
            );
            qb.build()
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }
    }

    Ok(())
}

#[async_trait]
impl ShowDetailStore for SqliteEngine {
    async fn get_show_detail(&self, show_id: &str) -> Result<Option<RichShowDetail>, EngineError> {
        let pool = self.acquire_details_pool().await?;

        let mut row: Option<ShowDetailRow> = sqlx::query_as(
            r#"SELECT
                s.id, s.title,
                COALESCE(d.original_title, s.original_title) AS original_title,
                COALESCE(d.origin_country, s.origin_country) AS origin_country,
                COALESCE(d.original_network, s.original_network) AS original_network,
                s.release_year, s.overview, s.poster_url, s.provider_ids,
                s.popularity, s.imdb_id, s.tvdb_id, d.backdrop_url, d.tagline, d.status,
                d.bbfc_rating, d.genres, d.episode_run_time, d.vote_average,
                d.next_episode_to_air, d.next_episode_season, d.next_episode_number,
                d.next_episode_name, d.next_episode_air_date
            FROM shows s
            LEFT JOIN show_details d ON s.id = d.show_id
            WHERE s.id = ?"#,
        )
        .bind(show_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        if row.is_none() {
            row = sqlx::query_as(
                r#"SELECT
                    s.id, s.title,
                    COALESCE(d.original_title, s.original_title) AS original_title,
                    COALESCE(d.origin_country, s.origin_country) AS origin_country,
                    COALESCE(d.original_network, s.original_network) AS original_network,
                    s.release_year, s.overview, s.poster_url, s.provider_ids,
                    s.popularity, s.imdb_id, s.tvdb_id, d.backdrop_url, d.tagline, d.status,
                    d.bbfc_rating, d.genres, d.episode_run_time, d.vote_average,
                    d.next_episode_to_air, d.next_episode_season, d.next_episode_number,
                    d.next_episode_name, d.next_episode_air_date
                FROM shows s
                LEFT JOIN show_details d ON s.id = d.show_id
                WHERE LOWER(TRIM(s.title)) = LOWER(TRIM(?)) OR LOWER(TRIM(s.original_title)) = LOWER(TRIM(?))
                LIMIT 1"#,
            )
            .bind(show_id)
            .bind(show_id)
            .fetch_optional(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        let Some(row) = row else {
            return Ok(None);
        };

        let resolved_id = row.id.clone();

        let trailer_row: Option<(String, String, String, i64)> = sqlx::query_as(
            "SELECT key, site, name, official FROM show_videos WHERE show_id = ? ORDER BY official DESC, rowid ASC LIMIT 1",
        )
        .bind(&resolved_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let provider_rows: Vec<(String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT provider_id, provider_name, icon_slug, url FROM show_providers WHERE show_id = ? ORDER BY rowid ASC",
        )
        .bind(&resolved_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let provider_links: Vec<ProviderDeepLink> = provider_rows
            .into_iter()
            .map(
                |(provider_id, provider_name, icon_slug, url)| ProviderDeepLink {
                    provider_id,
                    provider_name,
                    icon_slug,
                    url,
                },
            )
            .collect();

        let mut provider_ids: Vec<String> =
            serde_json::from_str(&row.provider_ids).unwrap_or_default();
        if provider_ids.is_empty() && !provider_links.is_empty() {
            provider_ids = provider_links
                .iter()
                .map(|l| l.provider_id.clone())
                .collect();
        }
        if provider_ids.is_empty() {
            if let Some(net) = row.original_network.as_deref() {
                if let Some(inferred) = shared::models::infer_uk_provider_from_network(
                    net,
                    row.origin_country.as_deref(),
                ) {
                    provider_ids.push(inferred.to_string());
                }
            }
        }

        let genres: Vec<String> = row
            .genres
            .as_deref()
            .and_then(|g| serde_json::from_str(g).ok())
            .unwrap_or_default();

        let trailer = trailer_row.map(|(key, site, name, official)| TrailerMetadata {
            key,
            site,
            name,
            official: official != 0,
        });

        // 1. Check if schedule_items has an upcoming episode on an enabled provider
        let uk_schedule_next: Option<(i64, i64, String, String, Option<String>, Option<String>)> =
            sqlx::query_as(
                r#"
            SELECT
                s.season_number,
                s.episode_number,
                s.episode_title,
                s.air_date,
                s.air_time,
                s.network_name
            FROM schedule_items s
            JOIN user_subscriptions u ON s.provider_id = u.provider_id
            WHERE (s.show_id = ? OR LOWER(TRIM(s.show_title)) = LOWER(TRIM(?)))
              AND u.is_enabled = 1
              AND s.air_date >= DATE('now')
            ORDER BY s.air_date ASC, s.air_time ASC
            LIMIT 1
            "#,
            )
            .bind(&resolved_id)
            .bind(&row.title)
            .fetch_optional(&pool)
            .await
            .unwrap_or(None);

        let next_episode_to_air = if let Some((
            s_num,
            ep_num,
            title,
            air_date,
            air_time,
            network_name,
        )) = uk_schedule_next
        {
            Some(NextEpisodeAirInfo {
                season_number: s_num as u32,
                episode_number: ep_num as u32,
                name: title,
                air_date,
                air_time: air_time.filter(|t| !t.trim().is_empty()),
                network_name: network_name.filter(|n| !n.trim().is_empty()),
            })
        } else {
            // Check if there are upcoming schedule items for this show ONLY on inaccessible providers
            let has_inaccessible_schedule_only: bool = sqlx::query_scalar(
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM schedule_items s
                    WHERE (s.show_id = ? OR LOWER(TRIM(s.show_title)) = LOWER(TRIM(?)))
                      AND s.air_date >= DATE('now')
                      AND NOT EXISTS (
                          SELECT 1 FROM user_subscriptions u
                          WHERE u.provider_id = s.provider_id AND u.is_enabled = 1
                      )
                )
                "#,
            )
            .bind(&resolved_id)
            .bind(&row.title)
            .fetch_one(&pool)
            .await
            .unwrap_or(false);

            let mut has_enabled_uk_provider: bool = sqlx::query_scalar(
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM show_providers sp
                    JOIN user_subscriptions u ON sp.provider_id = u.provider_id
                    WHERE sp.show_id = ? AND u.is_enabled = 1
                )
                "#,
            )
            .bind(&resolved_id)
            .fetch_one(&pool)
            .await
            .unwrap_or(false);

            if !has_enabled_uk_provider && !provider_ids.is_empty() {
                let enabled_subs: Vec<String> = sqlx::query_scalar(
                    "SELECT provider_id FROM user_subscriptions WHERE is_enabled = 1",
                )
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
                let subs_set: std::collections::HashSet<String> =
                    enabled_subs.into_iter().collect();
                has_enabled_uk_provider = provider_ids
                    .iter()
                    .any(|p| shared::models::matches_subscription(p, &subs_set));
            }

            let is_foreign_show = row
                .origin_country
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(|c| !c.eq_ignore_ascii_case("GB") && !c.eq_ignore_ascii_case("UK"))
                .unwrap_or(false);

            let is_foreign_without_uk_access = is_foreign_show && !has_enabled_uk_provider;

            if has_inaccessible_schedule_only || is_foreign_without_uk_access {
                None
            } else {
                let parsed_show_detail_next = parse_next_episode(
                    row.next_episode_to_air,
                    row.next_episode_season,
                    row.next_episode_number,
                    row.next_episode_name,
                    row.next_episode_air_date,
                );

                let mut next_ep = parsed_show_detail_next;

                let today = {
                    let now_secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    crate::pure::daily_export::format_rfc3339(now_secs)[..10].to_string()
                };

                // If show_details had no next episode, or if the stored next episode is in the past,
                // check the episodes table for the earliest upcoming episode (air_date >= DATE('now')).
                let needs_episodes_fallback = match &next_ep {
                    None => true,
                    Some(ep) => ep.air_date < today,
                };

                if needs_episodes_fallback {
                    let next_from_episodes: Option<(i64, i64, String, String)> = sqlx::query_as(
                        r#"
                        SELECT season_number, episode_number, name, air_date
                        FROM episodes
                        WHERE show_id = ?
                          AND air_date >= DATE('now')
                        ORDER BY air_date ASC, season_number ASC, episode_number ASC
                        LIMIT 1
                        "#,
                    )
                    .bind(&resolved_id)
                    .fetch_optional(&pool)
                    .await
                    .unwrap_or(None);

                    if let Some((s, e, name, air_date)) = next_from_episodes {
                        next_ep = Some(NextEpisodeAirInfo {
                            season_number: s as u32,
                            episode_number: e as u32,
                            name,
                            air_date,
                            air_time: None,
                            network_name: None,
                        });
                    }
                }

                // Enrich with broadcast time and network from schedule_items if missing
                if let Some(ref mut ep) = next_ep {
                    if ep.air_time.is_none() || ep.network_name.is_none() {
                        let show_broadcast_info: Option<(Option<String>, Option<String>)> =
                            sqlx::query_as(
                                r#"
                            SELECT s.air_time, s.network_name
                            FROM schedule_items s
                            WHERE (s.show_id = ? OR LOWER(TRIM(s.show_title)) = LOWER(TRIM(?)))
                              AND s.air_time IS NOT NULL AND TRIM(s.air_time) != ''
                            ORDER BY s.air_date DESC
                            LIMIT 1
                            "#,
                            )
                            .bind(&resolved_id)
                            .bind(&row.title)
                            .fetch_optional(&pool)
                            .await
                            .unwrap_or(None);

                        if let Some((ref time, ref net)) = show_broadcast_info {
                            if ep.air_time.is_none() {
                                ep.air_time = time
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|t| !t.is_empty())
                                    .map(String::from);
                            }
                            if ep.network_name.is_none() {
                                ep.network_name = net
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|n| !n.is_empty())
                                    .map(String::from);
                            }
                        }
                    }
                }

                next_ep
            }
        };

        let is_hydrated = row.status.is_some() || row.backdrop_url.is_some();

        Ok(Some(RichShowDetail {
            id: row.id,
            title: row.title,
            original_title: row.original_title,
            origin_country: row.origin_country,
            original_network: row.original_network,
            release_year: row.release_year.map(|y| y as u32),
            overview: row.overview,
            poster_url: row.poster_url,
            backdrop_url: row.backdrop_url,
            tagline: row.tagline,
            status: row.status,
            bbfc_rating: row.bbfc_rating,
            genres,
            episode_run_time: row.episode_run_time.map(|r| r as u32),
            vote_average: row.vote_average,
            popularity: row.popularity,
            provider_ids,
            provider_links,
            trailer,
            next_episode_to_air,
            imdb_id: row.imdb_id,
            tvdb_id: row.tvdb_id,
            is_hydrated,
            ..Default::default()
        }))
    }

    async fn upsert_rich_show_detail(
        &self,
        detail: &RichShowDetail,
        seasons: &[SeasonSummary],
        episodes: &[EpisodeRecord],
    ) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        let mut attempts = 0;
        loop {
            attempts += 1;
            let mut conn = match pool.acquire().await {
                Ok(c) => c,
                Err(e) => {
                    let err_str = e.to_string();
                    if attempts < 5 && (err_str.contains("locked") || err_str.contains("busy")) {
                        tokio::time::sleep(std::time::Duration::from_millis(50 * attempts)).await;
                        continue;
                    }
                    return Err(EngineError::DatabaseError(err_str));
                }
            };

            if let Err(e) = sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await {
                let err_str = e.to_string();
                if attempts < 5 && (err_str.contains("locked") || err_str.contains("busy")) {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * attempts)).await;
                    continue;
                }
                return Err(EngineError::DatabaseError(err_str));
            }

            let res = async {
                upsert_show_base_and_details(&mut conn, detail).await?;
                upsert_show_videos_and_providers(&mut conn, detail).await?;
                upsert_seasons_and_episodes(&mut conn, &detail.id, seasons, episodes).await?;
                sqlx::query("COMMIT")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
                Ok::<(), EngineError>(())
            }
            .await;

            if let Err(err) = res {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                let err_str = err.to_string();
                if attempts < 5 && (err_str.contains("locked") || err_str.contains("busy")) {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * attempts)).await;
                    continue;
                }
                return Err(err);
            }

            return Ok(());
        }
    }

    async fn upsert_season_and_episodes(
        &self,
        show_id: &str,
        season: &SeasonSummary,
        episodes: &[EpisodeRecord],
    ) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        let mut attempts = 0;
        loop {
            attempts += 1;
            let mut conn = match pool.acquire().await {
                Ok(c) => c,
                Err(e) => {
                    let err_str = e.to_string();
                    if attempts < 5 && (err_str.contains("locked") || err_str.contains("busy")) {
                        tokio::time::sleep(std::time::Duration::from_millis(50 * attempts)).await;
                        continue;
                    }
                    return Err(EngineError::DatabaseError(err_str));
                }
            };

            if let Err(e) = sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await {
                let err_str = e.to_string();
                if attempts < 5 && (err_str.contains("locked") || err_str.contains("busy")) {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * attempts)).await;
                    continue;
                }
                return Err(EngineError::DatabaseError(err_str));
            }

            let res = async {
                upsert_seasons_and_episodes(
                    &mut conn,
                    show_id,
                    std::slice::from_ref(season),
                    episodes,
                )
                .await?;
                sqlx::query("COMMIT")
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
                Ok::<(), EngineError>(())
            }
            .await;

            if let Err(err) = res {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                let err_str = err.to_string();
                if attempts < 5 && (err_str.contains("locked") || err_str.contains("busy")) {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * attempts)).await;
                    continue;
                }
                return Err(err);
            }

            return Ok(());
        }
    }

    async fn mark_show_stale_for_delta(&self, show_ids: &[String]) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        if show_ids.is_empty() {
            return Ok(());
        }

        for chunk in show_ids.chunks(500) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number, status, scheduled_at) ",
            );
            qb.push_values(chunk, |mut b, id| {
                b.push_bind(10i64)
                    .push("COALESCE((SELECT popularity FROM shows WHERE id = ")
                    .push_bind_unseparated(id)
                    .push_unseparated("), 0.0)")
                    .push_bind("show")
                    .push_bind(id)
                    .push_bind(-1i64)
                    .push_bind(0i64)
                    .push("CURRENT_TIMESTAMP");
            });
            qb.push(
                " ON CONFLICT(job_type, show_id, season_number) DO UPDATE SET \
                 priority = MAX(tmdb_jobs.priority, 10), \
                 status = CASE WHEN tmdb_jobs.status = 2 THEN 0 ELSE tmdb_jobs.status END, \
                 scheduled_at = CURRENT_TIMESTAMP",
            );
            qb.build()
                .execute(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        Ok(())
    }

    async fn get_shows_needing_update(&self, limit: usize) -> Result<Vec<String>, EngineError> {
        let pool = self.acquire_details_pool().await?;
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT show_id FROM tmdb_jobs WHERE status = 0 AND job_type = 'show' AND priority >= 10 ORDER BY priority DESC, popularity DESC LIMIT ?",
        )
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    async fn record_last_attempted(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        sqlx::query(
            "UPDATE tmdb_jobs SET attempts = attempts + 1 WHERE show_id = ? AND job_type = 'show' AND status = 0 AND NOT EXISTS (SELECT 1 FROM tmdb_jobs WHERE show_id = ? AND status = 1)",
        )
        .bind(show_id)
        .bind(show_id)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn mark_show_unavailable(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        sqlx::query("DELETE FROM tmdb_jobs WHERE show_id = ?")
            .bind(show_id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn get_last_delta_sweep_at(&self) -> Result<Option<String>, EngineError> {
        let pool = self.acquire_details_pool().await?;
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT last_delta_sweep_at FROM catalog_sync_metadata WHERE id = 1")
                .fetch_optional(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(row.and_then(|(ts,)| ts))
    }

    async fn set_last_delta_sweep_at(&self, timestamp: &str) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        sqlx::query(
            r#"
            INSERT INTO catalog_sync_metadata (id, last_synced_at, outcome, total_synced, last_delta_sweep_at, updated_at)
            VALUES (1, ?, 'Success', 0, ?, CURRENT_TIMESTAMP)
            ON CONFLICT(id) DO UPDATE SET
                last_synced_at = excluded.last_synced_at,
                last_delta_sweep_at = excluded.last_delta_sweep_at,
                updated_at = CURRENT_TIMESTAMP
            "#,
        )
        .bind(timestamp)
        .bind(timestamp)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn is_show_stale(&self, show_id: &str, max_age_secs: u64) -> Result<bool, EngineError> {
        let pool = self.acquire_details_pool().await?;
        let age: Option<(Option<i64>,)> = sqlx::query_as(
            "SELECT (strftime('%s', 'now') - strftime('%s', updated_at)) FROM show_details WHERE show_id = ?",
        )
        .bind(show_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        match age.and_then(|(sec,)| sec) {
            Some(elapsed_secs) => Ok(elapsed_secs > max_age_secs as i64),
            None => Ok(true),
        }
    }
}
