use async_trait::async_trait;
use shared::models::{EngineError, ExternalProviderSource, ProviderInfo};

use crate::sqlite::SqliteEngine;
use crate::traits::SubscriptionStore;

#[async_trait]
impl SubscriptionStore for SqliteEngine {
    async fn get_all_providers(&self, region: &str) -> Result<Vec<ProviderInfo>, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let rows: Vec<(String, String, String, Option<String>, i64, Option<i64>)> = sqlx::query_as(
            r#"
            SELECT
                p.id,
                p.name,
                p.provider_type,
                p.icon_slug,
                COALESCE(s.is_enabled, CASE WHEN p.provider_type IN ('seeded', 'free_to_air') THEN 1 ELSE 0 END) as is_enabled,
                p.display_priority
            FROM all_providers p
            JOIN provider_regions r ON p.id = r.provider_id
            LEFT JOIN user_subscriptions s ON p.id = s.provider_id
            WHERE r.region = ?
            ORDER BY
                p.display_priority ASC,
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
                |(id, name, provider_type, icon_slug, is_enabled, row_priority)| {
                    let display_priority = row_priority
                        .map(|p| p as u32)
                        .map(|p| {
                            if p == 100 {
                                shared::models::canonical_display_priority(&id)
                            } else {
                                p
                            }
                        })
                        .unwrap_or_else(|| shared::models::canonical_display_priority(&id));
                    ProviderInfo {
                        id,
                        name,
                        provider_type,
                        icon_slug,
                        is_enabled: is_enabled == 1,
                        display_priority,
                    }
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

        sqlx::query(
            r#"
            INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled, updated_at)
            SELECT id, 0, CURRENT_TIMESTAMP FROM all_providers
            "#,
        )
        .execute(&mut *tx)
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
            SELECT COALESCE(s.is_enabled, CASE WHEN p.provider_type IN ('seeded', 'free_to_air') THEN 1 ELSE 0 END)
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
    ) -> Result<ProviderInfo, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        super::provider_ingest::upsert_provider_with_external_id_impl(
            pool,
            source,
            external_id,
            name,
            icon_slug,
            region,
        )
        .await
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

    async fn upsert_grouped_providers(
        &self,
        providers: &[crate::pure::GroupedProvider],
        region: &str,
    ) -> Result<usize, EngineError> {
        let guard = self.pool.read().await;
        let pool = guard.as_ref().ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        super::provider_ingest::upsert_grouped_providers_impl(pool, providers, region).await
    }
}
