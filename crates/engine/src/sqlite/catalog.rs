use async_trait::async_trait;
use shared::models::{
    CatalogStats, CatalogSyncMetadata, EngineError, ShowSearchResult, SyncOutcome,
};
use sqlx::{Pool, Sqlite};

use crate::pure::fts_query::FtsQuerySanitizer;
use crate::sqlite::catalog_mapping::{map_show_tuple, ShowRowTuple};
use crate::traits::{
    CatalogStore, PosterStatus, ShowArtworkTarget, ShowMetadataUpdate, ShowSyncStatus,
};

impl crate::sqlite::SqliteEngine {
    async fn acquire_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }

    async fn set_posters_cached(&self, ids: &[String], cached: bool) -> Result<(), EngineError> {
        if ids.is_empty() {
            return Ok(());
        }
        let pool = self.acquire_pool().await?;
        let status_val = if cached {
            PosterStatus::Cached
        } else {
            PosterStatus::Remote
        }
        .as_db_value();
        for chunk in ids.chunks(100) {
            let mut qb = sqlx::QueryBuilder::new("UPDATE shows SET poster_status = ");
            qb.push_bind(status_val);
            qb.push(", updated_at = CURRENT_TIMESTAMP WHERE id IN (");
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

    async fn execute_search_query(
        pool: &Pool<Sqlite>,
        fts_expr: &str,
        raw_query: &str,
        limit: i64,
    ) -> Result<Vec<ShowRowTuple>, EngineError> {
        sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.title,
                s.release_year,
                s.overview,
                s.poster_url,
                s.provider_ids,
                s.popularity,
                s.poster_status,
                s.imdb_id,
                s.tvdb_id
            FROM shows_fts f
            JOIN shows s ON f.rowid = s.rowid
            WHERE shows_fts MATCH ?
            ORDER BY
                CASE
                    WHEN LOWER(s.title) = ? OR LOWER(COALESCE(s.original_title, '')) = ? THEN 1
                    WHEN LOWER(s.title) LIKE ? || '%' OR LOWER(COALESCE(s.original_title, '')) LIKE ? || '%' THEN 2
                    WHEN LOWER(s.title) LIKE '%' || ? || '%' OR LOWER(COALESCE(s.original_title, '')) LIKE '%' || ? || '%' THEN 3
                    ELSE 4
                END,
                COALESCE(s.popularity, 0.0) DESC
            LIMIT ?
            "#,
        )
        .bind(fts_expr)
        .bind(raw_query)
        .bind(raw_query)
        .bind(raw_query)
        .bind(raw_query)
        .bind(raw_query)
        .bind(raw_query)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))
    }
}

#[async_trait]
impl CatalogStore for crate::sqlite::SqliteEngine {
    async fn search_shows(&self, query: &str) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let trimmed_query = query.trim();
        if trimmed_query.is_empty() {
            return Ok(Vec::new());
        }

        let sanitized = FtsQuerySanitizer::sanitize(trimmed_query);
        if sanitized.is_empty() {
            return Ok(Vec::new());
        }

        let raw_query = trimmed_query.to_lowercase();
        let title_fts = format!("{{title original_title}}: {sanitized}");

        // 1. Fast path: Search restricted to title and original_title columns
        let mut rows = Self::execute_search_query(&pool, &title_fts, &raw_query, 20).await?;

        // 2. Fallback: If title matches did not fill 20 results and query is at least 3 characters,
        // supplement specifically with overview matches (instead of scanning all columns again)
        if rows.len() < 20 && raw_query.len() >= 3 {
            let remaining = (20 - rows.len()) as i64;
            let existing_ids: std::collections::HashSet<String> =
                rows.iter().map(|r| r.0.clone()).collect();
            let overview_fts = format!("{{overview}}: {sanitized}");
            let overview_rows =
                Self::execute_search_query(&pool, &overview_fts, &raw_query, remaining + rows.len() as i64).await?;
            for row in overview_rows {
                if !existing_ids.contains(&row.0) {
                    rows.push(row);
                    if rows.len() >= 20 {
                        break;
                    }
                }
            }
        }

        Ok(rows.into_iter().map(map_show_tuple).collect())
    }

    async fn upsert_shows(&self, shows: &[ShowSearchResult]) -> Result<(), EngineError> {
        let pool = self.acquire_pool().await?;
        if shows.is_empty() {
            return Ok(());
        }
        let mut conn = pool
            .acquire()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        for chunk in shows.chunks(500) {
            sqlx::query("BEGIN IMMEDIATE")
                .execute(&mut *conn)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            for show in chunk {
                let provider_ids_json = serde_json::to_string(&show.provider_ids)
                    .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

                let is_meta_cached = if show.imdb_id.is_some() || show.tvdb_id.is_some() {
                    1i64
                } else {
                    0i64
                };

                let res = sqlx::query(
                    r#"
                    INSERT INTO shows (
                        id, title, original_title, release_year, overview, poster_url, provider_ids, popularity, imdb_id, tvdb_id, metadata_status, updated_at
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
                    ON CONFLICT(id) DO UPDATE SET
                        title = CASE
                            WHEN shows.metadata_status IN (1, 2) THEN shows.title
                            WHEN shows.original_title IS NOT NULL AND shows.original_title != '' AND shows.title != shows.original_title THEN shows.title
                            ELSE excluded.title
                        END,
                        original_title = CASE
                            WHEN shows.metadata_status IN (1, 2) THEN shows.original_title
                            WHEN shows.original_title IS NOT NULL AND shows.original_title != '' AND shows.title != shows.original_title THEN shows.original_title
                            ELSE excluded.original_title
                        END,
                        release_year = COALESCE(excluded.release_year, shows.release_year),
                        overview = COALESCE(shows.overview, excluded.overview),
                        poster_url = COALESCE(shows.poster_url, excluded.poster_url),
                        provider_ids = CASE WHEN shows.metadata_status IN (1, 2) THEN shows.provider_ids ELSE excluded.provider_ids END,
                        popularity = excluded.popularity,
                        imdb_id = COALESCE(excluded.imdb_id, shows.imdb_id),
                        tvdb_id = COALESCE(excluded.tvdb_id, shows.tvdb_id),
                        metadata_status = CASE WHEN shows.metadata_status = 1 OR excluded.metadata_status = 1 THEN 1 ELSE 0 END,
                        updated_at = CURRENT_TIMESTAMP
                    WHERE (shows.metadata_status NOT IN (1, 2) AND shows.title != excluded.title)
                       OR shows.release_year IS NOT excluded.release_year
                       OR (excluded.imdb_id IS NOT NULL AND shows.imdb_id IS NULL)
                       OR (excluded.tvdb_id IS NOT NULL AND shows.tvdb_id IS NULL)
                    "#,
                )
                .bind(&show.id)
                .bind(&show.title)
                .bind(&show.title)
                .bind(show.release_year.map(|y| y as i64))
                .bind(&show.overview)
                .bind(&show.poster_url)
                .bind(&provider_ids_json)
                .bind(show.popularity)
                .bind(&show.imdb_id)
                .bind(&show.tvdb_id)
                .bind(is_meta_cached)
                .execute(&mut *conn)
                .await;

                if let Err(error) = res {
                    let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                    return Err(EngineError::DatabaseError(error.to_string()));
                }
            }

            sqlx::query("COMMIT")
                .execute(&mut *conn)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            tokio::task::yield_now().await;
        }

        Ok(())
    }

    async fn get_catalog_stats(&self) -> Result<CatalogStats, EngineError> {
        let pool = self.acquire_pool().await?;

        let count_row: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            r#"
            SELECT
                (SELECT COUNT(*) FROM shows),
                (SELECT COUNT(*) FROM shows INDEXED BY idx_shows_metadata_status WHERE metadata_status IN (1, 2)),
                (SELECT COUNT(*) FROM shows INDEXED BY idx_shows_poster_status WHERE poster_status = 1),
                (SELECT COUNT(*) FROM shows INDEXED BY idx_shows_episodes_pacing WHERE episodes_status IN (1, 2)),
                (SELECT COUNT(*) FROM shows INDEXED BY idx_shows_needs_update WHERE needs_update = 1),
                (SELECT COUNT(*) FROM show_details INDEXED BY idx_show_details_backdrop_pacing WHERE backdrop_status = 1)
            "#,
        )
        .fetch_one(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let meta_row: Option<(String,)> =
            sqlx::query_as("SELECT last_synced_at FROM catalog_sync_metadata WHERE id = 1")
                .fetch_optional(&pool)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let total_shows = count_row.0 as u64;
        let cached_posters = count_row.2 as u64;
        let cached_backdrops = count_row.5 as u64;
        let cached_images = cached_posters + cached_backdrops;
        let total_images = total_shows * 2;

        Ok(CatalogStats {
            total_shows,
            detailed_shows: count_row.1 as u64,
            last_synced_at: meta_row.map(|(ts,)| ts),
            cached_images,
            total_images,
            shows_with_episodes: count_row.3 as u64,
            pending_updates: count_row.4 as u64,
        })
    }

    async fn checkpoint(&self) -> Result<(), EngineError> {
        self.wal_checkpoint().await
    }

    async fn get_sync_metadata(&self) -> Result<Option<CatalogSyncMetadata>, EngineError> {
        let pool = self.acquire_pool().await?;

        let row: Option<(String, String, i64)> = sqlx::query_as(
            r#"
            SELECT last_synced_at, outcome, total_synced
            FROM catalog_sync_metadata
            WHERE id = 1
            "#,
        )
        .fetch_optional(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        match row {
            Some((last_synced_at, outcome_str, total_synced)) => {
                let outcome: SyncOutcome =
                    serde_json::from_str(&outcome_str).unwrap_or(SyncOutcome::Failed(outcome_str));
                Ok(Some(CatalogSyncMetadata {
                    last_synced_at,
                    outcome,
                    total_synced: total_synced as u64,
                }))
            }
            None => Ok(None),
        }
    }

    async fn set_sync_metadata(&self, metadata: &CatalogSyncMetadata) -> Result<(), EngineError> {
        let pool = self.acquire_pool().await?;
        let outcome_str = serde_json::to_string(&metadata.outcome)
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        sqlx::query(
            r#"
            INSERT INTO catalog_sync_metadata (id, last_synced_at, outcome, total_synced, updated_at)
            VALUES (1, ?, ?, ?, CURRENT_TIMESTAMP)
            ON CONFLICT(id) DO UPDATE SET
                last_synced_at = excluded.last_synced_at,
                outcome = excluded.outcome,
                total_synced = excluded.total_synced,
                updated_at = CURRENT_TIMESTAMP
            "#,
        )
        .bind(&metadata.last_synced_at)
        .bind(&outcome_str)
        .bind(metadata.total_synced as i64)
        .execute(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(())
    }

    async fn get_unhydrated_popular_shows(&self, limit: usize) -> Result<Vec<String>, EngineError> {
        let shows = self.get_unhydrated_shows_metadata(limit).await?;
        Ok(shows.into_iter().map(|s| s.id).collect())
    }

    async fn get_unhydrated_shows_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<ShowRowTuple> = sqlx::query_as(
            r#"
            SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id
            FROM shows
            WHERE (poster_status = 0 AND (poster_url IS NULL OR poster_url != 'none')) OR overview IS NULL
            ORDER BY popularity DESC, rowid ASC
            LIMIT ?
            "#,
        )
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows.into_iter().map(map_show_tuple).collect())
    }

    async fn get_shows_missing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<ShowRowTuple> = sqlx::query_as(
            r#"
            SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id
            FROM shows
            WHERE metadata_status = 0
            ORDER BY popularity DESC, rowid ASC
            LIMIT ?
            "#,
        )
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows.into_iter().map(map_show_tuple).collect())
    }

    async fn get_shows_needing_hydration(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<ShowRowTuple> = sqlx::query_as(
            r#"
            SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id
            FROM (
                SELECT * FROM (
                    SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id, rowid AS r_id
                    FROM shows
                    WHERE metadata_status = 0
                      AND (last_attempted_at IS NULL OR last_attempted_at < datetime('now', '-15 minutes'))
                    ORDER BY popularity DESC, rowid ASC
                    LIMIT ?
                )
                UNION
                SELECT * FROM (
                    SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id, rowid AS r_id
                    FROM shows
                    WHERE episodes_status = 0
                      AND metadata_status != 2
                      AND (last_attempted_at IS NULL OR last_attempted_at < datetime('now', '-15 minutes'))
                    ORDER BY popularity DESC, rowid ASC
                    LIMIT ?
                )
            )
            ORDER BY popularity DESC, r_id ASC
            LIMIT ?
            "#,
        )
        .bind(limit as i64)
        .bind(limit as i64)
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows.into_iter().map(map_show_tuple).collect())
    }

    async fn get_shows_needing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        self.get_shows_missing_metadata(limit).await
    }

    async fn get_shows_needing_image_cache(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<ShowRowTuple> = sqlx::query_as(
            r#"
            SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id
            FROM shows
            WHERE poster_status = 0 AND (poster_url LIKE 'https://%' OR poster_url LIKE 'http://%')
            ORDER BY popularity DESC, rowid ASC
            LIMIT ?
            "#,
        )
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows.into_iter().map(map_show_tuple).collect())
    }

    async fn get_shows_needing_artwork_cache(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowArtworkTarget>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<(String, Option<String>, i64, Option<String>, i64)> = sqlx::query_as(
            r#"
            SELECT id, poster_url, poster_status, backdrop_url, backdrop_status
            FROM (
                SELECT * FROM (
                    SELECT
                        s.id,
                        s.poster_url,
                        s.poster_status,
                        d.backdrop_url,
                        COALESCE(d.backdrop_status, 2) AS backdrop_status,
                        s.popularity,
                        s.rowid AS r_id
                    FROM shows s INDEXED BY idx_shows_poster_status
                    LEFT JOIN show_details d ON s.id = d.show_id
                    WHERE s.poster_status = 0 AND s.poster_url IS NOT NULL AND s.poster_url != 'none'
                    ORDER BY s.popularity DESC, s.rowid ASC
                    LIMIT ?
                )
                UNION
                SELECT * FROM (
                    SELECT
                        s.id,
                        s.poster_url,
                        s.poster_status,
                        d.backdrop_url,
                        d.backdrop_status,
                        s.popularity,
                        s.rowid AS r_id
                    FROM show_details d INDEXED BY idx_show_details_backdrop_pacing
                    JOIN shows s ON d.show_id = s.id
                    WHERE d.backdrop_status = 0 AND d.backdrop_url IS NOT NULL AND d.backdrop_url != 'none'
                    ORDER BY s.popularity DESC, s.rowid ASC
                    LIMIT ?
                )
            )
            ORDER BY popularity DESC, r_id ASC
            LIMIT ?
            "#,
        )
        .bind(limit as i64)
        .bind(limit as i64)
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows
            .into_iter()
            .map(
                |(id, poster_url, poster_status, backdrop_url, backdrop_status)| {
                    ShowArtworkTarget {
                        id,
                        poster_url,
                        poster_status,
                        backdrop_url,
                        backdrop_status,
                    }
                },
            )
            .collect())
    }

    async fn mark_backdrop_cached(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_pool().await?;
        sqlx::query(
            "UPDATE show_details SET backdrop_status = 1, updated_at = CURRENT_TIMESTAMP WHERE show_id = ?",
        )
        .bind(show_id)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn mark_backdrop_unavailable(&self, show_id: &str) -> Result<(), EngineError> {
        let pool = self.acquire_pool().await?;
        sqlx::query(
            "UPDATE show_details SET backdrop_status = 2, updated_at = CURRENT_TIMESTAMP WHERE show_id = ?",
        )
        .bind(show_id)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(())
    }

    async fn update_show_metadata(
        &self,
        id: &str,
        poster_url: Option<&str>,
        release_year: Option<u32>,
        overview: Option<&str>,
        imdb_id: Option<&str>,
        tvdb_id: Option<&str>,
    ) -> Result<(), EngineError> {
        let pool = self.acquire_pool().await?;
        sqlx::query(
            "UPDATE shows SET \
             poster_url = COALESCE(?, poster_url), \
             release_year = COALESCE(?, release_year), \
             overview = COALESCE(?, overview), \
             imdb_id = COALESCE(?, imdb_id), \
             tvdb_id = COALESCE(?, tvdb_id), \
             metadata_status = 1, \
             updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        )
        .bind(poster_url)
        .bind(release_year.map(|y| y as i64))
        .bind(overview)
        .bind(imdb_id)
        .bind(tvdb_id)
        .bind(id)
        .execute(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(())
    }

    async fn update_shows_metadata_batch(
        &self,
        updates: &[ShowMetadataUpdate],
    ) -> Result<(), EngineError> {
        if updates.is_empty() {
            return Ok(());
        }
        let pool = self.acquire_pool().await?;
        for chunk in updates.chunks(100) {
            let mut qb = sqlx::QueryBuilder::new(
                "WITH batch(id, title, original_title, poster_url, release_year, overview, poster_status, imdb_id, tvdb_id, metadata_status) AS (",
            );
            qb.push_values(chunk, |mut b, u| {
                let poster_status_val = u.poster_status.map(PosterStatus::as_db_value);
                let metadata_status_val = u.metadata_status.map(ShowSyncStatus::as_db_value);
                b.push_bind(&u.id)
                    .push_bind(u.title.as_deref())
                    .push_bind(u.original_title.as_deref())
                    .push_bind(u.poster_url.as_deref())
                    .push_bind(u.release_year.map(|y| y as i64))
                    .push_bind(u.overview.as_deref())
                    .push_bind(poster_status_val)
                    .push_bind(u.imdb_id.as_deref())
                    .push_bind(u.tvdb_id.as_deref())
                    .push_bind(metadata_status_val);
            });
            qb.push(
                ") UPDATE shows SET \
                 title = COALESCE(batch.title, shows.title), \
                 original_title = COALESCE(batch.original_title, shows.original_title), \
                 poster_url = COALESCE(batch.poster_url, shows.poster_url), \
                 release_year = COALESCE(batch.release_year, shows.release_year), \
                 overview = COALESCE(batch.overview, shows.overview), \
                 poster_status = COALESCE(batch.poster_status, shows.poster_status), \
                 imdb_id = COALESCE(batch.imdb_id, shows.imdb_id), \
                 tvdb_id = COALESCE(batch.tvdb_id, shows.tvdb_id), \
                 metadata_status = COALESCE(batch.metadata_status, shows.metadata_status), \
                 updated_at = CURRENT_TIMESTAMP \
                 FROM batch WHERE shows.id = batch.id",
            );
            qb.build()
                .execute(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        Ok(())
    }

    async fn mark_posters_cached(&self, ids: &[String]) -> Result<(), EngineError> {
        self.set_posters_cached(ids, true).await
    }

    async fn mark_posters_uncached(&self, ids: &[String]) -> Result<(), EngineError> {
        self.set_posters_cached(ids, false).await
    }

    async fn get_show_by_id(&self, id: &str) -> Result<Option<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let mut row: Option<ShowRowTuple> = sqlx::query_as(
            "SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id FROM shows WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        if row.is_none() {
            row = sqlx::query_as(
                "SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_status, imdb_id, tvdb_id FROM shows WHERE LOWER(TRIM(title)) = LOWER(TRIM(?)) OR LOWER(TRIM(original_title)) = LOWER(TRIM(?)) LIMIT 1",
            )
            .bind(id)
            .bind(id)
            .fetch_optional(&pool)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        }

        Ok(row.map(map_show_tuple))
    }

    async fn get_show_id_by_imdb(&self, imdb_id: &str) -> Result<Option<String>, EngineError> {
        let pool = self.acquire_pool().await?;
        let row: Option<(String,)> =
            sqlx::query_as("SELECT id FROM shows WHERE imdb_id = ? LIMIT 1")
                .bind(imdb_id)
                .fetch_optional(&pool)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        Ok(row.map(|(id,)| id))
    }

    async fn get_raw_poster_url(&self, id: &str) -> Result<Option<String>, EngineError> {
        let pool = self.acquire_pool().await?;
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT poster_url FROM shows WHERE id = ?")
                .bind(id)
                .fetch_optional(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(row
            .and_then(|(u,)| u)
            .filter(|u| !u.trim().is_empty() && u.trim() != "none"))
    }

    async fn get_raw_backdrop_url(&self, id: &str) -> Result<Option<String>, EngineError> {
        let pool = self.acquire_pool().await?;
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT backdrop_url FROM show_details WHERE show_id = ?")
                .bind(id)
                .fetch_optional(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(row
            .and_then(|(u,)| u)
            .filter(|u| !u.trim().is_empty() && u.trim() != "none"))
    }

    async fn get_existing_show_titles(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT id, COALESCE(original_title, title) FROM shows")
                .fetch_all(&pool)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        Ok(rows.into_iter().collect())
    }
}
