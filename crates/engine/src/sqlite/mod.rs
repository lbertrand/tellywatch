use async_trait::async_trait;
use shared::models::{DbStatus, EngineError, ExternalProviderSource};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

use sqlx::{Pool, Sqlite};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

use crate::traits::StorageEngine;
pub mod catalog;

/// SQLite database storage engine implementation with WAL mode and embedded migrations.
#[derive(Debug, Clone)]
pub struct SqliteEngine {
    db_path: PathBuf,
    pool: Arc<RwLock<Option<Pool<Sqlite>>>>,
}

impl SqliteEngine {
    /// Creates a new `SqliteEngine` instance targeting the specified database path.
    pub fn new(db_path: impl Into<PathBuf>) -> Self {
        Self {
            db_path: db_path.into(),
            pool: Arc::new(RwLock::new(None)),
        }
    }

    /// Returns the default database path `~/.tellywatch/tellywatch.db`.
    pub fn default_path() -> Result<PathBuf, EngineError> {
        let home = dirs::home_dir().ok_or_else(|| {
            EngineError::DatabaseError("Unable to locate user home directory".to_string())
        })?;
        Ok(home.join(".tellywatch").join("tellywatch.db"))
    }

    /// Creates a new `SqliteEngine` using the default database path.
    pub fn new_default() -> Result<Self, EngineError> {
        Ok(Self::new(Self::default_path()?))
    }

    /// Returns the path to the database file.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Returns the active SQLite connection pool if initialized.
    pub async fn pool(&self) -> Option<Pool<Sqlite>> {
        self.pool.read().await.clone()
    }
}

#[async_trait]
impl StorageEngine for SqliteEngine {
    async fn initialize(&self) -> Result<(), EngineError> {
        if let Some(parent) = self.db_path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|error| {
                EngineError::DatabaseError(format!("Failed to create database directory: {error}"))
            })?;
        }

        let connect_options = SqliteConnectOptions::new()
            .filename(&self.db_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(std::time::Duration::from_secs(30));

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .acquire_timeout(std::time::Duration::from_secs(30))
            .connect_with(connect_options)
            .await
            .map_err(|error| {
                EngineError::DatabaseError(format!("Failed to connect to SQLite: {error}"))
            })?;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|error| {
                EngineError::MigrationError(format!("Failed to run migrations: {error}"))
            })?;

        info!(path = %self.db_path.display(), "SQLite storage engine initialized with WAL mode");

        let mut guard = self.pool.write().await;
        *guard = Some(pool);

        Ok(())
    }

    async fn check_health(&self) -> Result<DbStatus, EngineError> {
        let guard = self.pool.read().await;
        let pool = match guard.as_ref() {
            Some(pool) => pool,
            None => return Ok(DbStatus::Disconnected),
        };

        match sqlx::query("SELECT 1").execute(pool).await {
            Ok(_) => Ok(DbStatus::Connected),
            Err(error) => Ok(DbStatus::Error(error.to_string())),
        }
    }
}

#[async_trait]
impl crate::traits::SubscriptionStore for SqliteEngine {
    async fn get_all_providers(
        &self,
        region: &str,
    ) -> Result<Vec<shared::models::ProviderInfo>, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let rows: Vec<(String, String, String, Option<String>, i64)> = sqlx::query_as(
            r#"
            SELECT
                p.id,
                p.name,
                p.provider_type,
                p.icon_slug,
                COALESCE(s.is_enabled, CASE WHEN p.provider_type = 'dynamic' THEN 0 ELSE 1 END) as is_enabled
            FROM all_providers p
            JOIN provider_regions r ON p.id = r.provider_id
            LEFT JOIN user_subscriptions s ON p.id = s.provider_id
            WHERE r.region = ?
            ORDER BY
                CASE WHEN p.provider_type = 'seeded' THEN 0 WHEN p.provider_type = 'free_to_air' THEN 0 ELSE 1 END,
                p.name ASC
            "#,
        )
        .bind(region)
        .fetch_all(pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows
            .into_iter()
            .map(
                |(id, name, provider_type, icon_slug, is_enabled)| shared::models::ProviderInfo {
                    id,
                    name,
                    provider_type,
                    icon_slug,
                    is_enabled: is_enabled == 1,
                },
            )
            .collect())
    }

    async fn update_subscriptions(&self, enabled_ids: &[String]) -> Result<(), EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let valid_rows: Vec<(String,)> = sqlx::query_as("SELECT id FROM all_providers")
            .fetch_all(pool)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let valid_set: std::collections::HashSet<String> =
            valid_rows.into_iter().map(|(id,)| id).collect();

        for id in enabled_ids {
            if !valid_set.contains(id) {
                return Err(EngineError::NotFound(format!(
                    "Invalid provider ID: '{id}' does not exist in all_providers"
                )));
            }
        }

        let mut tx = pool
            .begin()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        sqlx::query("UPDATE user_subscriptions SET is_enabled = 0")
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        for id in enabled_ids {
            sqlx::query(
                r#"
                INSERT INTO user_subscriptions (provider_id, is_enabled, updated_at)
                VALUES (?, 1, CURRENT_TIMESTAMP)
                ON CONFLICT(provider_id) DO UPDATE SET is_enabled = 1, updated_at = CURRENT_TIMESTAMP
                "#,
            )
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(())
    }

    async fn is_provider_enabled(&self, provider_id: &str) -> Result<bool, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let row: Option<(i64,)> = sqlx::query_as(
            r#"
            SELECT COALESCE(s.is_enabled, 1)
            FROM all_providers p
            LEFT JOIN user_subscriptions s ON p.id = s.provider_id
            WHERE p.id = ?
            "#,
        )
        .bind(provider_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        match row {
            Some((is_enabled,)) => Ok(is_enabled == 1),
            None => Err(EngineError::NotFound(format!(
                "Provider '{provider_id}' not found"
            ))),
        }
    }

    async fn upsert_provider_with_external_id(
        &self,
        source: ExternalProviderSource,
        external_id: &str,
        name: &str,
        icon_slug: Option<&str>,
        region: &str,
    ) -> Result<shared::models::ProviderInfo, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let source_str = source.as_str();

        let mut tx = pool
            .begin()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let existing: Option<(String, String, String, Option<String>, i64)> = sqlx::query_as(
            r#"
            SELECT
                p.id,
                p.name,
                p.provider_type,
                p.icon_slug,
                COALESCE(s.is_enabled, CASE WHEN p.provider_type = 'dynamic' THEN 0 ELSE 1 END) as is_enabled
            FROM provider_external_ids pe
            JOIN all_providers p ON pe.provider_id = p.id
            LEFT JOIN user_subscriptions s ON p.id = s.provider_id
            WHERE pe.source = ? AND pe.external_id = ?
            "#,
        )
        .bind(source_str)
        .bind(external_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        let provider_info = if let Some((id, _, ptype, existing_icon, is_enabled)) = existing {
            let final_icon = icon_slug.map(|s| s.to_string()).or(existing_icon);
            sqlx::query(
                r#"
                UPDATE all_providers
                SET name = ?, icon_slug = COALESCE(?, icon_slug)
                WHERE id = ?
                "#,
            )
            .bind(name)
            .bind(icon_slug)
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO provider_regions (provider_id, region)
                VALUES (?, ?)
                "#,
            )
            .bind(&id)
            .bind(region)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            shared::models::ProviderInfo {
                id,
                name: name.to_string(),
                provider_type: ptype,
                is_enabled: is_enabled == 1,
                icon_slug: final_icon,
            }
        } else {
            let new_id = uuid::Uuid::new_v4().to_string();

            sqlx::query(
                r#"
                INSERT INTO all_providers (id, name, provider_type, icon_slug)
                VALUES (?, ?, 'dynamic', ?)
                "#,
            )
            .bind(&new_id)
            .bind(name)
            .bind(icon_slug)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled)
                VALUES (?, 0)
                "#,
            )
            .bind(&new_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO provider_regions (provider_id, region)
                VALUES (?, ?)
                "#,
            )
            .bind(&new_id)
            .bind(region)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR REPLACE INTO provider_external_ids (provider_id, source, external_id)
                VALUES (?, ?, ?)
                "#,
            )
            .bind(&new_id)
            .bind(source_str)
            .bind(external_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            shared::models::ProviderInfo {
                id: new_id,
                name: name.to_string(),
                provider_type: "dynamic".to_string(),
                is_enabled: false,
                icon_slug: icon_slug.map(|s| s.to_string()),
            }
        };

        tx.commit()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(provider_info)
    }

    async fn find_provider_by_external_id(
        &self,
        source: ExternalProviderSource,
        external_id: &str,
    ) -> Result<Option<String>, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let row: Option<(String,)> = sqlx::query_as(
            r#"
            SELECT provider_id
            FROM provider_external_ids
            WHERE source = ? AND external_id = ?
            "#,
        )
        .bind(source.as_str())
        .bind(external_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(row.map(|(id,)| id))
    }

    async fn cache_tvmaze_mapping(
        &self,
        provider_id: &str,
        network_id: &str,
    ) -> Result<(), EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        sqlx::query(
            r#"
            INSERT OR REPLACE INTO provider_external_ids (provider_id, source, external_id)
            VALUES (?, 'tvmaze', ?)
            "#,
        )
        .bind(provider_id)
        .bind(network_id)
        .execute(pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(())
    }
}

#[async_trait]
impl crate::traits::ScheduleStore for SqliteEngine {
    async fn get_filtered_schedule(
        &self,
    ) -> Result<Vec<shared::models::ScheduleItem>, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let rows: Vec<(
            String,
            String,
            String,
            i64,
            i64,
            String,
            String,
            String,
            String,
            i64,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            r#"
            SELECT
                s.id,
                s.show_title,
                s.episode_title,
                s.season_number,
                s.episode_number,
                s.air_date,
                s.air_time,
                s.provider_id,
                p.name as provider_name,
                s.is_free_to_air,
                s.deep_link,
                s.poster_url
            FROM schedule_items s
            JOIN all_providers p ON s.provider_id = p.id
            JOIN user_subscriptions u ON s.provider_id = u.provider_id
            WHERE u.is_enabled = 1
            ORDER BY
                s.is_free_to_air DESC,
                s.air_date ASC,
                s.air_time ASC,
                s.show_title ASC
            "#,
        )
        .fetch_all(pool)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    show_title,
                    episode_title,
                    season,
                    episode,
                    air_date,
                    air_time,
                    provider_id,
                    provider_name,
                    is_free_to_air,
                    deep_link,
                    poster_url,
                )| {
                    shared::models::ScheduleItem {
                        id,
                        show_title,
                        episode_title,
                        season_number: season as u32,
                        episode_number: episode as u32,
                        air_date,
                        air_time,
                        provider_id,
                        provider_name,
                        is_free_to_air: is_free_to_air == 1,
                        deep_link,
                        poster_url,
                        description: None,
                    }
                },
            )
            .collect())
    }

    async fn insert_schedule_items(
        &self,
        items: &[shared::models::ScheduleItem],
    ) -> Result<(), EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let mut tx = pool
            .begin()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        for item in items {
            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air, deep_link, poster_url
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    show_title = excluded.show_title,
                    episode_title = excluded.episode_title,
                    season_number = excluded.season_number,
                    episode_number = excluded.episode_number,
                    air_date = excluded.air_date,
                    air_time = excluded.air_time,
                    provider_id = excluded.provider_id,
                    is_free_to_air = excluded.is_free_to_air,
                    deep_link = excluded.deep_link,
                    poster_url = excluded.poster_url
                "#,
            )
            .bind(&item.id)
            .bind(&item.show_title)
            .bind(&item.episode_title)
            .bind(item.season_number as i64)
            .bind(item.episode_number as i64)
            .bind(&item.air_date)
            .bind(&item.air_time)
            .bind(&item.provider_id)
            .bind(if item.is_free_to_air { 1i64 } else { 0i64 })
            .bind(&item.deep_link)
            .bind(&item.poster_url)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        Ok(())
    }
}
