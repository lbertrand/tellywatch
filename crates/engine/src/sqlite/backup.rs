use async_trait::async_trait;
use shared::models::{
    canonical_provider_display_name, normalize_ignored_title, BackupIgnoredShow,
    BackupRestoreSummary, BackupSubscriptionEntry, BackupWatchedEpisode, BackupWatchlistShow,
    EngineError, UserBackupPayload, USER_BACKUP_SCHEMA_VERSION,
};
use sqlx::{Pool, Sqlite, SqliteConnection};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use crate::sqlite::SqliteEngine;
use crate::traits::{SnapshotExportArtifact, UserBackupStore};

type SubscriptionExportRow = (String, i64, Option<String>, Option<String>, Option<String>);

type WatchlistExportRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
);

type IgnoredExportRow = (Option<String>, String, String, Option<String>, String);

impl SqliteEngine {
    async fn acquire_backup_pool(&self) -> Result<Pool<Sqlite>, EngineError> {
        self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })
    }

    pub(crate) async fn export_user_backup_impl(&self) -> Result<UserBackupPayload, EngineError> {
        let pool = self.acquire_backup_pool().await?;

        let sub_rows: Vec<SubscriptionExportRow> = sqlx::query_as(
            r#"
                SELECT
                    s.provider_id,
                    s.is_enabled,
                    p.name,
                    p.provider_type,
                    p.icon_slug
                FROM user_subscriptions s
                LEFT JOIN all_providers p ON s.provider_id = p.id
                ORDER BY s.provider_id ASC
                "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to export subscriptions: {e}")))?;

        let subscriptions = sub_rows
            .into_iter()
            .map(
                |(provider_id, is_enabled, name, provider_type, icon_slug)| {
                    BackupSubscriptionEntry {
                        provider_id,
                        is_enabled: is_enabled != 0,
                        name,
                        provider_type,
                        icon_slug,
                    }
                },
            )
            .collect();

        let watchlist_rows: Vec<WatchlistExportRow> = sqlx::query_as(
            r#"
            SELECT
                w.show_id,
                COALESCE(NULLIF(TRIM(s.title), ''), w.show_id),
                s.original_title,
                s.poster_url,
                s.release_year,
                COALESCE(sd.origin_country, s.origin_country),
                COALESCE(sd.original_network, s.original_network),
                w.created_at
            FROM watchlist w
            LEFT JOIN shows s ON w.show_id = s.id
            LEFT JOIN show_details sd ON w.show_id = sd.show_id
            ORDER BY w.created_at ASC, w.show_id ASC
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to export watchlist: {e}")))?;

        let watchlist = watchlist_rows
            .into_iter()
            .map(
                |(
                    show_id,
                    title,
                    original_title,
                    poster_url,
                    release_year,
                    origin_country,
                    original_network,
                    added_at,
                )| BackupWatchlistShow {
                    show_id,
                    title,
                    original_title,
                    poster_url,
                    release_year: release_year.and_then(|y| u32::try_from(y).ok()),
                    origin_country,
                    original_network,
                    added_at,
                },
            )
            .collect();

        let watched_rows: Vec<(String, i64, i64, Option<String>)> = sqlx::query_as(
            r#"
            SELECT show_id, season_number, episode_number, watched_at
            FROM user_watch_history
            ORDER BY show_id ASC, season_number ASC, episode_number ASC
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to export watch history: {e}")))?;

        let watched_episodes = watched_rows
            .into_iter()
            .filter_map(|(show_id, season_number, episode_number, watched_at)| {
                let s = u32::try_from(season_number).ok()?;
                let e = u32::try_from(episode_number).ok()?;
                Some(BackupWatchedEpisode {
                    show_id,
                    season_number: s,
                    episode_number: e,
                    watched_at,
                })
            })
            .collect();

        let ignored_rows: Vec<IgnoredExportRow> = sqlx::query_as(
            r#"
                SELECT show_id, title, normalized_title, poster_url, created_at
                FROM ignored_shows
                ORDER BY created_at ASC, id ASC
                "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to export ignored shows: {e}")))?;

        let ignored_shows = ignored_rows
            .into_iter()
            .map(
                |(show_id, title, normalized_title, poster_url, created_at)| BackupIgnoredShow {
                    show_id,
                    title,
                    normalized_title: Some(normalized_title),
                    poster_url,
                    created_at: Some(created_at),
                },
            )
            .collect();

        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        Ok(UserBackupPayload {
            schema_version: USER_BACKUP_SCHEMA_VERSION,
            exported_at: crate::pure::daily_export::format_rfc3339(now_secs),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            subscriptions,
            watchlist,
            watched_episodes,
            ignored_shows,
        })
    }

    pub(crate) async fn import_user_backup_impl(
        &self,
        payload: &UserBackupPayload,
    ) -> Result<BackupRestoreSummary, EngineError> {
        if payload.schema_version != USER_BACKUP_SCHEMA_VERSION {
            return Err(EngineError::DatabaseError(format!(
                "Unsupported backup schema version {} (expected {})",
                payload.schema_version, USER_BACKUP_SCHEMA_VERSION
            )));
        }

        let pool = self.acquire_backup_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| EngineError::DatabaseError(format!("Failed to start transaction: {e}")))?;

        let restored_subscriptions =
            import_subscriptions_tx(&mut tx, &payload.subscriptions).await?;
        let restored_watchlist_shows = import_watchlist_tx(&mut tx, &payload.watchlist).await?;
        let restored_watched_episodes =
            import_watch_history_tx(&mut tx, &payload.watchlist, &payload.watched_episodes).await?;
        let restored_ignored_shows =
            import_ignored_shows_tx(&mut tx, &payload.ignored_shows).await?;
        let queued_hydration_shows = enqueue_unhydrated_watchlist_tx(&mut tx).await?;

        tx.commit().await.map_err(|e| {
            EngineError::DatabaseError(format!("Failed to commit backup restore transaction: {e}"))
        })?;

        Ok(BackupRestoreSummary {
            restored_watchlist_shows,
            restored_watched_episodes,
            restored_subscriptions,
            queued_hydration_shows,
            restored_ignored_shows,
        })
    }
}

async fn import_subscriptions_tx(
    conn: &mut SqliteConnection,
    subscriptions: &[BackupSubscriptionEntry],
) -> Result<u64, EngineError> {
    let mut count = 0u64;
    for sub in subscriptions {
        let trimmed_id = sub.provider_id.trim();
        if trimmed_id.is_empty() {
            continue;
        }
        let provider_name = sub
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .or_else(|| canonical_provider_display_name(trimmed_id).map(str::to_string))
            .unwrap_or_else(|| trimmed_id.to_string());
        let provider_type = sub
            .provider_type
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("dynamic");

        sqlx::query(
            r#"
            INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug)
            VALUES (?, ?, ?, ?)
            "#,
        )
        .bind(trimmed_id)
        .bind(&provider_name)
        .bind(provider_type)
        .bind(&sub.icon_slug)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to ensure provider stub: {e}")))?;

        sqlx::query(
            r#"
            INSERT OR IGNORE INTO provider_regions (provider_id, region)
            VALUES (?, 'GB')
            "#,
        )
        .bind(trimmed_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            EngineError::DatabaseError(format!("Failed to ensure provider region: {e}"))
        })?;

        sqlx::query(
            r#"
            INSERT INTO user_subscriptions (provider_id, is_enabled, updated_at)
            VALUES (?, ?, CURRENT_TIMESTAMP)
            ON CONFLICT(provider_id) DO UPDATE SET
                is_enabled = excluded.is_enabled,
                updated_at = CURRENT_TIMESTAMP
            "#,
        )
        .bind(trimmed_id)
        .bind(if sub.is_enabled { 1i64 } else { 0i64 })
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to restore subscription: {e}")))?;

        count += 1;
    }
    Ok(count)
}

async fn import_watchlist_tx(
    conn: &mut SqliteConnection,
    watchlist: &[BackupWatchlistShow],
) -> Result<u64, EngineError> {
    for show in watchlist {
        let show_id = show.show_id.trim();
        if show_id.is_empty() {
            continue;
        }
        let title = if show.title.trim().is_empty() {
            show_id
        } else {
            show.title.trim()
        };
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO shows (
                id, title, original_title, poster_url, release_year, origin_country, original_network
            ) VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(show_id)
        .bind(title)
        .bind(&show.original_title)
        .bind(&show.poster_url)
        .bind(show.release_year.map(|y| y as i64))
        .bind(&show.origin_country)
        .bind(&show.original_network)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to upsert show stub: {e}")))?;
    }

    sqlx::query("DELETE FROM watchlist")
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to clear watchlist: {e}")))?;

    let mut count = 0u64;
    for show in watchlist {
        let show_id = show.show_id.trim();
        if show_id.is_empty() {
            continue;
        }
        let res = sqlx::query(
            r#"
            INSERT INTO watchlist (show_id, created_at)
            VALUES (?, COALESCE(?, CURRENT_TIMESTAMP))
            ON CONFLICT(show_id) DO NOTHING
            "#,
        )
        .bind(show_id)
        .bind(&show.added_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to restore watchlist row: {e}")))?;
        count += res.rows_affected();
    }
    Ok(count)
}

async fn import_watch_history_tx(
    conn: &mut SqliteConnection,
    watchlist: &[BackupWatchlistShow],
    watched_episodes: &[BackupWatchedEpisode],
) -> Result<u64, EngineError> {
    let watchlist_ids: HashSet<&str> = watchlist.iter().map(|s| s.show_id.trim()).collect();
    let mut extra_show_ids: BTreeSet<&str> = BTreeSet::new();
    let mut seasons: BTreeSet<(&str, u32)> = BTreeSet::new();

    for ep in watched_episodes {
        let show_id = ep.show_id.trim();
        if show_id.is_empty() {
            continue;
        }
        if !watchlist_ids.contains(show_id) {
            extra_show_ids.insert(show_id);
        }
        seasons.insert((show_id, ep.season_number));
    }

    for show_id in extra_show_ids {
        sqlx::query("INSERT OR IGNORE INTO shows (id, title) VALUES (?, ?)")
            .bind(show_id)
            .bind(show_id)
            .execute(&mut *conn)
            .await
            .map_err(|e| {
                EngineError::DatabaseError(format!("Failed to ensure watched show stub: {e}"))
            })?;
    }

    for (show_id, season_num) in seasons {
        let season_name = if season_num == 0 {
            "Specials".to_string()
        } else {
            format!("Season {season_num}")
        };
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO seasons (show_id, season_number, episode_count, name)
            VALUES (?, ?, 0, ?)
            "#,
        )
        .bind(show_id)
        .bind(season_num as i64)
        .bind(season_name)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to ensure season stub: {e}")))?;
    }

    sqlx::query("DELETE FROM user_watch_history")
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to clear watch history: {e}")))?;

    let mut count = 0u64;
    for ep in watched_episodes {
        let show_id = ep.show_id.trim();
        if show_id.is_empty() {
            continue;
        }
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO episodes (show_id, season_number, episode_number, name)
            VALUES (?, ?, ?, ?)
            "#,
        )
        .bind(show_id)
        .bind(ep.season_number as i64)
        .bind(ep.episode_number as i64)
        .bind(format!("Episode {}", ep.episode_number))
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to ensure episode stub: {e}")))?;

        let res = sqlx::query(
            r#"
            INSERT INTO user_watch_history (show_id, season_number, episode_number, watched_at)
            VALUES (?, ?, ?, COALESCE(?, CURRENT_TIMESTAMP))
            ON CONFLICT(show_id, season_number, episode_number) DO NOTHING
            "#,
        )
        .bind(show_id)
        .bind(ep.season_number as i64)
        .bind(ep.episode_number as i64)
        .bind(&ep.watched_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            EngineError::DatabaseError(format!("Failed to restore watched episode: {e}"))
        })?;
        count += res.rows_affected();
    }

    Ok(count)
}

async fn import_ignored_shows_tx(
    conn: &mut SqliteConnection,
    ignored_shows: &[BackupIgnoredShow],
) -> Result<u64, EngineError> {
    sqlx::query("DELETE FROM ignored_shows")
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to clear ignored shows: {e}")))?;

    let mut count = 0u64;
    for item in ignored_shows {
        let title = item.title.trim();
        let show_id = item
            .show_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let resolved_title = if !title.is_empty() {
            title
        } else if let Some(sid) = show_id {
            sid
        } else {
            continue;
        };
        let norm = item
            .normalized_title
            .as_deref()
            .map(normalize_ignored_title)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| normalize_ignored_title(resolved_title));
        if norm.is_empty() {
            continue;
        }
        let res = sqlx::query(
            r#"
            INSERT INTO ignored_shows (show_id, normalized_title, title, poster_url, created_at)
            VALUES (?, ?, ?, ?, COALESCE(?, CURRENT_TIMESTAMP))
            ON CONFLICT(normalized_title) DO NOTHING
            "#,
        )
        .bind(show_id)
        .bind(norm)
        .bind(resolved_title)
        .bind(&item.poster_url)
        .bind(&item.created_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            EngineError::DatabaseError(format!("Failed to restore ignored show row: {e}"))
        })?;
        count += res.rows_affected();
    }
    Ok(count)
}

async fn enqueue_unhydrated_watchlist_tx(conn: &mut SqliteConnection) -> Result<u64, EngineError> {
    let unhydrated: Vec<(String, f64)> = sqlx::query_as(
        r#"
        SELECT w.show_id, COALESCE(s.popularity, 0.0)
        FROM watchlist w
        LEFT JOIN shows s ON w.show_id = s.id
        LEFT JOIN show_details d ON w.show_id = d.show_id
        WHERE d.show_id IS NULL OR (d.status IS NULL AND d.backdrop_url IS NULL)
        "#,
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| {
        EngineError::DatabaseError(format!("Failed to query unhydrated watchlist shows: {e}"))
    })?;

    let mut queued = 0u64;
    for (show_id, popularity) in unhydrated {
        sqlx::query(
            r#"
            INSERT INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number)
            VALUES (100, ?, 'show', ?, -1)
            ON CONFLICT(job_type, show_id, season_number) DO UPDATE SET
                priority = MAX(tmdb_jobs.priority, 100),
                popularity = MAX(tmdb_jobs.popularity, excluded.popularity),
                status = CASE WHEN tmdb_jobs.status = 2 THEN 0 ELSE tmdb_jobs.status END,
                scheduled_at = CURRENT_TIMESTAMP
            "#,
        )
        .bind(popularity)
        .bind(&show_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Failed to enqueue hydration job: {e}")))?;
        queued += 1;
    }

    Ok(queued)
}

#[async_trait]
impl UserBackupStore for SqliteEngine {
    async fn export_user_backup(&self) -> Result<UserBackupPayload, EngineError> {
        self.export_user_backup_impl().await
    }

    async fn import_user_backup(
        &self,
        payload: &UserBackupPayload,
    ) -> Result<BackupRestoreSummary, EngineError> {
        self.import_user_backup_impl(payload).await
    }

    async fn export_full_database_snapshot(&self) -> Result<SnapshotExportArtifact, EngineError> {
        self.export_full_database_snapshot_impl().await
    }

    async fn replace_database_from_gzip(&self, gzip_path: &Path) -> Result<u64, EngineError> {
        self.replace_database_from_gzip_impl(gzip_path).await
    }
}
