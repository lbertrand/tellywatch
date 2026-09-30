use async_trait::async_trait;
use shared::models::{
    CatalogStats, CatalogSyncMetadata, EngineError, ShowSearchResult, SyncOutcome,
};
use sqlx::{Pool, Sqlite};

use crate::pure::fts_query::FtsQuerySanitizer;
use crate::traits::{CatalogStore, ShowMetadataUpdate};

type ShowRowTuple = (
    String,
    String,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
    Option<f64>,
    Option<i64>,
);

fn map_show_tuple(row: ShowRowTuple) -> ShowSearchResult {
    let (
        id,
        title,
        release_year,
        overview,
        poster_url,
        provider_ids_json,
        popularity,
        poster_cached,
    ) = row;
    let provider_ids: Vec<String> = serde_json::from_str(&provider_ids_json).unwrap_or_default();
    let resolved_poster = if let Some(ref url) = poster_url {
        let trimmed = url.trim();
        if trimmed.is_empty() || trimmed == "none" {
            None
        } else if trimmed.starts_with('/') {
            Some(trimmed.to_string())
        } else if poster_cached.unwrap_or(0) == 1 {
            Some(format!("/api/v1/images/posters/{id}.jpg"))
        } else {
            Some(trimmed.to_string())
        }
    } else if poster_cached.unwrap_or(0) == 1 {
        Some(format!("/api/v1/images/posters/{id}.jpg"))
    } else {
        None
    };

    ShowSearchResult {
        id,
        title,
        release_year: release_year.map(|y| y as u32),
        overview,
        poster_url: resolved_poster,
        provider_ids,
        popularity,
    }
}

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
        let cached_val = if cached { 1 } else { 0 };
        for chunk in ids.chunks(100) {
            let mut qb = sqlx::QueryBuilder::new(format!(
                "UPDATE shows SET poster_cached = {cached_val}, updated_at = CURRENT_TIMESTAMP WHERE id IN ("
            ));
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
}

#[async_trait]
impl CatalogStore for crate::sqlite::SqliteEngine {
    async fn search_shows(&self, query: &str) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let sanitized = FtsQuerySanitizer::sanitize(query);

        if sanitized.trim().len() < 2 {
            return Ok(Vec::new());
        }

        let raw_query = query.trim().to_lowercase();
        let rows: Vec<ShowRowTuple> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.title,
                s.release_year,
                s.overview,
                s.poster_url,
                s.provider_ids,
                s.popularity,
                s.poster_cached
            FROM shows_fts f
            JOIN shows s ON f.id = s.id
            WHERE shows_fts MATCH ?
            ORDER BY
                CASE
                    WHEN LOWER(s.title) = ? THEN 1
                    WHEN LOWER(s.title) LIKE ? || '%' THEN 2
                    WHEN LOWER(s.title) LIKE '%' || ? || '%' THEN 3
                    ELSE 4
                END,
                COALESCE(s.popularity, 0.0) DESC
            LIMIT 20
            "#,
        )
        .bind(&sanitized)
        .bind(&raw_query)
        .bind(&raw_query)
        .bind(&raw_query)
        .fetch_all(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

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

                let res = sqlx::query(
                    r#"
                    INSERT INTO shows (
                        id, title, release_year, overview, poster_url, provider_ids, popularity, updated_at
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP)
                    ON CONFLICT(id) DO UPDATE SET
                        title = excluded.title,
                        release_year = excluded.release_year,
                        overview = excluded.overview,
                        poster_url = excluded.poster_url,
                        provider_ids = excluded.provider_ids,
                        popularity = excluded.popularity,
                        updated_at = CURRENT_TIMESTAMP
                    WHERE shows.title != excluded.title
                       OR shows.release_year IS NOT excluded.release_year
                    "#,
                )
                .bind(&show.id)
                .bind(&show.title)
                .bind(show.release_year.map(|y| y as i64))
                .bind(&show.overview)
                .bind(&show.poster_url)
                .bind(&provider_ids_json)
                .bind(show.popularity)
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

        let count_row: (i64, i64) = sqlx::query_as(
            r#"
            SELECT
                COUNT(*),
                COUNT(CASE WHEN overview IS NOT NULL OR (poster_url IS NOT NULL AND poster_url != '') THEN 1 END)
            FROM shows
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

        Ok(CatalogStats {
            total_shows: count_row.0 as u64,
            detailed_shows: count_row.1 as u64,
            last_synced_at: meta_row.map(|(ts,)| ts),
        })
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
            SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_cached
            FROM shows
            WHERE (poster_cached = 0 AND (poster_url IS NULL OR poster_url != 'none')) OR overview IS NULL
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

    async fn get_shows_needing_metadata(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<ShowRowTuple> = sqlx::query_as(
            r#"
            SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_cached
            FROM shows
            WHERE overview IS NULL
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

    async fn get_shows_needing_image_cache(
        &self,
        limit: usize,
    ) -> Result<Vec<ShowSearchResult>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<ShowRowTuple> = sqlx::query_as(
            r#"
            SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_cached
            FROM shows
            WHERE poster_cached = 0 AND (poster_url LIKE 'https://%' OR poster_url LIKE 'http://%')
            ORDER BY popularity DESC, rowid ASC
            LIMIT ?
            "#,
        )
        .bind(limit as i64)
        .fetch_all(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    title,
                    release_year,
                    overview,
                    poster_url,
                    provider_ids_json,
                    popularity,
                    _,
                )| {
                    let provider_ids = serde_json::from_str(&provider_ids_json).unwrap_or_default();
                    ShowSearchResult {
                        id,
                        title,
                        release_year: release_year.map(|y| y as u32),
                        overview,
                        poster_url,
                        provider_ids,
                        popularity,
                    }
                },
            )
            .collect())
    }

    async fn update_show_metadata(
        &self,
        id: &str,
        poster_url: Option<&str>,
        release_year: Option<u32>,
        overview: Option<&str>,
    ) -> Result<(), EngineError> {
        let pool = self.acquire_pool().await?;
        sqlx::query(
            "UPDATE shows SET poster_url = COALESCE(?, poster_url), release_year = COALESCE(?, release_year), overview = COALESCE(?, overview), updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(poster_url)
        .bind(release_year.map(|y| y as i64))
        .bind(overview)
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
        let mut conn = pool
            .acquire()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        for update in updates {
            let cached_val = update.poster_cached.map(|b| if b { 1i64 } else { 0i64 });
            let res = sqlx::query(
                "UPDATE shows SET poster_url = COALESCE(?, poster_url), release_year = COALESCE(?, release_year), overview = COALESCE(?, overview), poster_cached = COALESCE(?, poster_cached), updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            )
            .bind(update.poster_url.as_deref())
            .bind(update.release_year.map(|y| y as i64))
            .bind(update.overview.as_deref())
            .bind(cached_val)
            .bind(&update.id)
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
        let row: Option<ShowRowTuple> = sqlx::query_as(
            "SELECT id, title, release_year, overview, poster_url, provider_ids, popularity, poster_cached FROM shows WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(row.map(map_show_tuple))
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

    async fn get_existing_show_titles(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, EngineError> {
        let pool = self.acquire_pool().await?;
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT id, title FROM shows")
            .fetch_all(&pool)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        Ok(rows.into_iter().collect())
    }
}
