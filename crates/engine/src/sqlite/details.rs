use async_trait::async_trait;
use shared::models::{
    EngineError, EpisodeRecord, EpisodeSyncStatus, NextEpisodeAirInfo, ProviderDeepLink,
    RichShowDetail, SeasonSummary, TrailerMetadata,
};
use sqlx::{Pool, Sqlite, SqliteConnection};
use std::collections::HashSet;

use crate::sqlite::SqliteEngine;
use crate::traits::{ShowDetailStore, ShowSyncStatus};

#[derive(sqlx::FromRow)]
struct ShowDetailRow {
    id: String,
    title: String,
    release_year: Option<i64>,
    overview: Option<String>,
    poster_url: Option<String>,
    provider_ids: String,
    popularity: Option<f64>,
    imdb_id: Option<String>,
    tvdb_id: Option<String>,
    backdrop_url: Option<String>,
    tagline: Option<String>,
    status: Option<String>,
    bbfc_rating: Option<String>,
    genres: Option<String>,
    episode_run_time: Option<i64>,
    vote_average: Option<f64>,
    next_episode_to_air: Option<String>,
    next_episode_season: Option<i64>,
    next_episode_number: Option<i64>,
    next_episode_name: Option<String>,
    next_episode_air_date: Option<String>,
}

impl SqliteEngine {
    async fn acquire_details_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }
}

fn parse_next_episode(
    json_col: Option<String>,
    season: Option<i64>,
    number: Option<i64>,
    name: Option<String>,
    air_date: Option<String>,
) -> Option<NextEpisodeAirInfo> {
    if let Some(raw) = json_col {
        if let Ok(parsed) = serde_json::from_str::<NextEpisodeAirInfo>(&raw) {
            return Some(parsed);
        }
    }
    let (s, e, date) = (season?, number?, air_date?);
    Some(NextEpisodeAirInfo {
        season_number: s as u32,
        episode_number: e as u32,
        name: name.unwrap_or_else(|| format!("Episode {e}")),
        air_date: date,
    })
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
    let effective_provider_ids: Vec<String> = if !detail.provider_ids.is_empty() {
        detail.provider_ids.clone()
    } else {
        detail
            .provider_links
            .iter()
            .map(|l| l.provider_id.clone())
            .collect()
    };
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
            id, title, release_year, overview, poster_url, provider_ids, popularity,
            imdb_id, tvdb_id, metadata_status, episodes_status, needs_update,
            last_attempted_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            release_year = COALESCE(excluded.release_year, shows.release_year),
            overview = COALESCE(excluded.overview, shows.overview),
            poster_url = COALESCE(excluded.poster_url, shows.poster_url),
            provider_ids = excluded.provider_ids,
            popularity = COALESCE(excluded.popularity, shows.popularity),
            imdb_id = COALESCE(excluded.imdb_id, shows.imdb_id),
            tvdb_id = COALESCE(excluded.tvdb_id, shows.tvdb_id),
            metadata_status = excluded.metadata_status,
            episodes_status = excluded.episodes_status,
            needs_update = 0,
            last_attempted_at = CURRENT_TIMESTAMP,
            updated_at = CURRENT_TIMESTAMP"#,
    )
    .bind(&detail.id)
    .bind(title)
    .bind(detail.release_year.map(|y| y as i64))
    .bind(&detail.overview)
    .bind(&detail.poster_url)
    .bind(&provider_ids_json)
    .bind(detail.popularity)
    .bind(&detail.imdb_id)
    .bind(&detail.tvdb_id)
    .bind(ShowSyncStatus::Completed.as_db_value())
    .bind(EpisodeSyncStatus::Completed.as_db_value())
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
            show_id, backdrop_url, backdrop_status, tagline, status, bbfc_rating, genres,
            episode_run_time, vote_average, next_episode_to_air,
            next_episode_season, next_episode_number, next_episode_name, next_episode_air_date,
            updated_at
        ) VALUES (
            ?, ?,
            CASE WHEN ? IS NULL OR ? = '' OR ? = 'none' THEN 2 ELSE 0 END,
            ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP
        )
        ON CONFLICT(show_id) DO UPDATE SET
            backdrop_url = excluded.backdrop_url,
            backdrop_status = CASE
                WHEN excluded.backdrop_url IS NULL OR excluded.backdrop_url = '' OR excluded.backdrop_url = 'none' THEN 2
                WHEN show_details.backdrop_url != excluded.backdrop_url THEN 0
                ELSE show_details.backdrop_status
            END,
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
    .bind(&detail.backdrop_url)
    .bind(&detail.backdrop_url)
    .bind(&detail.backdrop_url)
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

async fn upsert_show_videos_and_providers(
    conn: &mut SqliteConnection,
    detail: &RichShowDetail,
) -> Result<(), EngineError> {
    sqlx::query("DELETE FROM show_videos WHERE show_id = ?")
        .bind(&detail.id)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    if let Some(ref trailer) = detail.trailer {
        sqlx::query(
            "INSERT INTO show_videos (show_id, key, site, name, video_type, official) VALUES (?, ?, ?, ?, 'Trailer', ?)",
        )
        .bind(&detail.id)
        .bind(&trailer.key)
        .bind(&trailer.site)
        .bind(&trailer.name)
        .bind(i64::from(trailer.official))
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
    }

    sqlx::query("DELETE FROM show_providers WHERE show_id = ?")
        .bind(&detail.id)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    for link in &detail.provider_links {
        sqlx::query(
            r#"INSERT INTO show_providers (show_id, provider_id, provider_name, icon_slug, url, region)
            VALUES (?, ?, ?, ?, ?, 'GB')
            ON CONFLICT(show_id, provider_id) DO UPDATE SET
                provider_name = excluded.provider_name,
                icon_slug = excluded.icon_slug,
                url = excluded.url"#,
        )
        .bind(&detail.id)
        .bind(&link.provider_id)
        .bind(&link.provider_name)
        .bind(&link.icon_slug)
        .bind(&link.url)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
    }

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
        sqlx::query(
            r#"INSERT INTO seasons (show_id, season_number, episode_count, name)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(show_id, season_number) DO UPDATE SET
                episode_count = excluded.episode_count,
                name = excluded.name"#,
        )
        .bind(show_id)
        .bind(season.season_number as i64)
        .bind(season.episode_count as i64)
        .bind(&season.name)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
    }

    for episode in episodes {
        if known_seasons.insert(episode.season_number) {
            let count = episodes
                .iter()
                .filter(|ep| ep.season_number == episode.season_number)
                .count() as i64;
            sqlx::query(
                r#"INSERT INTO seasons (show_id, season_number, episode_count, name)
                VALUES (?, ?, ?, ?)
                ON CONFLICT(show_id, season_number) DO NOTHING"#,
            )
            .bind(show_id)
            .bind(episode.season_number as i64)
            .bind(count)
            .bind(format!("Season {}", episode.season_number))
            .execute(&mut *conn)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        sqlx::query(
            r#"INSERT INTO episodes (show_id, season_number, episode_number, name, air_date, overview)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(show_id, season_number, episode_number) DO UPDATE SET
                name = excluded.name,
                air_date = excluded.air_date,
                overview = excluded.overview"#,
        )
        .bind(show_id)
        .bind(episode.season_number as i64)
        .bind(episode.episode_number as i64)
        .bind(&episode.name)
        .bind(&episode.air_date)
        .bind(&episode.overview)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
    }

    Ok(())
}

#[async_trait]
impl ShowDetailStore for SqliteEngine {
    async fn get_show_detail(&self, show_id: &str) -> Result<Option<RichShowDetail>, EngineError> {
        let pool = self.acquire_details_pool().await?;

        let row: Option<ShowDetailRow> = sqlx::query_as(
            r#"SELECT
                s.id, s.title, s.release_year, s.overview, s.poster_url, s.provider_ids,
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

        let Some(row) = row else {
            return Ok(None);
        };

        let trailer_row: Option<(String, String, String, i64)> = sqlx::query_as(
            "SELECT key, site, name, official FROM show_videos WHERE show_id = ? ORDER BY official DESC, rowid ASC LIMIT 1",
        )
        .bind(show_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let provider_rows: Vec<(String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT provider_id, provider_name, icon_slug, url FROM show_providers WHERE show_id = ? ORDER BY rowid ASC",
        )
        .bind(show_id)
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

        let next_episode_to_air = parse_next_episode(
            row.next_episode_to_air,
            row.next_episode_season,
            row.next_episode_number,
            row.next_episode_name,
            row.next_episode_air_date,
        );

        Ok(Some(RichShowDetail {
            id: row.id,
            title: row.title,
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
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        upsert_show_base_and_details(&mut tx, detail).await?;
        upsert_show_videos_and_providers(&mut tx, detail).await?;
        upsert_seasons_and_episodes(&mut tx, &detail.id, seasons, episodes).await?;

        tx.commit()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn mark_show_stale_for_delta(&self, show_ids: &[String]) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        if show_ids.is_empty() {
            return Ok(());
        }

        for chunk in show_ids.chunks(500) {
            let mut qb = sqlx::QueryBuilder::new(
                "UPDATE shows SET needs_update = 1, priority = MAX(priority, 1), updated_at = CURRENT_TIMESTAMP WHERE id IN (",
            );
            let mut sep = qb.separated(", ");
            for id in chunk {
                sep.push_bind(id);
            }
            sep.push_unseparated(")");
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
            "SELECT id FROM shows INDEXED BY idx_shows_needs_update WHERE needs_update = 1 ORDER BY priority DESC, popularity DESC LIMIT ?"
        )
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    async fn record_last_attempted(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        sqlx::query("UPDATE shows SET last_attempted_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(show_id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn mark_show_unavailable(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_details_pool().await?;
        sqlx::query(
            "UPDATE shows SET metadata_status = 2, episodes_status = 2, last_attempted_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(show_id)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }
}
