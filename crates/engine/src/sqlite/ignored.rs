use std::collections::HashSet;

use async_trait::async_trait;
use shared::models::{normalize_ignored_title, EngineError, IgnoredShowEntry};

use crate::sqlite::SqliteEngine;
use crate::traits::IgnoredShowStore;

/// Read-time filter for user-ignored shows by TMDB `show_id` or normalized title.
#[derive(Debug, Default)]
pub(crate) struct IgnoredShowFilter {
    show_ids: HashSet<String>,
    normalized_titles: HashSet<String>,
}

impl IgnoredShowFilter {
    pub(crate) fn is_empty(&self) -> bool {
        self.show_ids.is_empty() && self.normalized_titles.is_empty()
    }

    pub(crate) fn is_ignored(&self, show_id: Option<&str>, title: &str) -> bool {
        if self.is_empty() {
            return false;
        }
        if let Some(sid) = show_id.map(str::trim).filter(|s| !s.is_empty()) {
            if self.show_ids.contains(sid) {
                return true;
            }
        }
        let norm = normalize_ignored_title(title);
        !norm.is_empty() && self.normalized_titles.contains(&norm)
    }
}

impl SqliteEngine {
    /// Loads the current `ignored_shows` filter; returns an empty filter if uninitialized or on error.
    pub(crate) async fn load_ignored_filter(&self) -> IgnoredShowFilter {
        let Some(pool) = self.pool().await else {
            return IgnoredShowFilter::default();
        };
        let rows: Vec<(Option<String>, String)> =
            sqlx::query_as("SELECT show_id, normalized_title FROM ignored_shows")
                .fetch_all(&pool)
                .await
                .unwrap_or_default();

        let mut filter = IgnoredShowFilter::default();
        for (show_id, norm_title) in rows {
            if let Some(sid) = show_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                filter.show_ids.insert(sid);
            }
            let clean_norm = norm_title.trim().to_ascii_lowercase();
            if !clean_norm.is_empty() {
                filter.normalized_titles.insert(clean_norm);
            }
        }
        filter
    }
}

#[async_trait]
impl IgnoredShowStore for SqliteEngine {
    async fn get_ignored_shows(&self) -> Result<Vec<IgnoredShowEntry>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let rows: Vec<(i64, Option<String>, String, String, Option<String>, String)> =
            sqlx::query_as(
                "SELECT id, show_id, normalized_title, title, poster_url, created_at \
                 FROM ignored_shows \
                 ORDER BY LOWER(title) ASC, id ASC",
            )
            .fetch_all(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows
            .into_iter()
            .map(
                |(id, show_id, normalized_title, title, poster_url, created_at)| IgnoredShowEntry {
                    id,
                    show_id,
                    normalized_title,
                    title,
                    poster_url,
                    created_at,
                },
            )
            .collect())
    }

    async fn add_ignored_show(
        &self,
        show_id: Option<&str>,
        title: &str,
        poster_url: Option<&str>,
    ) -> Result<IgnoredShowEntry, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let clean_sid = show_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let mut resolved_title = title.trim().to_string();
        let mut resolved_poster = poster_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        if let Some(ref sid) = clean_sid {
            if resolved_title.is_empty() || resolved_poster.is_none() {
                if let Ok(Some((db_title, db_poster))) =
                    sqlx::query_as::<_, (String, Option<String>)>(
                        "SELECT title, poster_url FROM shows WHERE id = ? LIMIT 1",
                    )
                    .bind(sid)
                    .fetch_optional(&pool)
                    .await
                {
                    if resolved_title.is_empty() {
                        resolved_title = db_title;
                    }
                    if resolved_poster.is_none() {
                        resolved_poster = db_poster;
                    }
                }
            }
            if resolved_title.is_empty() {
                resolved_title = sid.clone();
            }
        }

        if resolved_title.is_empty() {
            return Err(EngineError::DatabaseError(
                "Ignored show requires a non-empty title or show_id".to_string(),
            ));
        }

        let normalized_title = normalize_ignored_title(&resolved_title);
        if normalized_title.is_empty() {
            return Err(EngineError::DatabaseError(
                "Ignored show title cannot be empty".to_string(),
            ));
        }

        let row: (i64, Option<String>, String, String, Option<String>, String) = sqlx::query_as(
            r#"
            INSERT INTO ignored_shows (show_id, normalized_title, title, poster_url)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(normalized_title) DO UPDATE SET
                show_id = COALESCE(excluded.show_id, ignored_shows.show_id),
                poster_url = COALESCE(excluded.poster_url, ignored_shows.poster_url),
                title = excluded.title
            RETURNING id, show_id, normalized_title, title, poster_url, created_at
            "#,
        )
        .bind(&clean_sid)
        .bind(&normalized_title)
        .bind(&resolved_title)
        .bind(&resolved_poster)
        .fetch_one(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(IgnoredShowEntry {
            id: row.0,
            show_id: row.1,
            normalized_title: row.2,
            title: row.3,
            poster_url: row.4,
            created_at: row.5,
        })
    }

    async fn remove_ignored_show(&self, id: i64) -> Result<bool, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let res = sqlx::query("DELETE FROM ignored_shows WHERE id = ?")
            .bind(id)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(res.rows_affected() > 0)
    }

    async fn remove_ignored_show_by_key(
        &self,
        show_id: Option<&str>,
        title: Option<&str>,
    ) -> Result<u64, EngineError> {
        let clean_sid = show_id.map(str::trim).filter(|s| !s.is_empty());
        let clean_norm = title.map(normalize_ignored_title).filter(|s| !s.is_empty());

        if clean_sid.is_none() && clean_norm.is_none() {
            return Ok(0);
        }

        let pool = self.acquire_watchlist_pool().await?;
        let mut total = 0u64;

        if let Some(sid) = clean_sid {
            let res = sqlx::query("DELETE FROM ignored_shows WHERE show_id = ?")
                .bind(sid)
                .execute(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
            total += res.rows_affected();
        }
        if let Some(norm) = clean_norm {
            let res = sqlx::query("DELETE FROM ignored_shows WHERE normalized_title = ?")
                .bind(norm)
                .execute(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
            total += res.rows_affected();
        }

        Ok(total)
    }
}
