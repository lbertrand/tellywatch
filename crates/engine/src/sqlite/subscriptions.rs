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
            .map(|(id, name, provider_type, icon_slug, is_enabled)| {
                let display_priority = shared::models::canonical_display_priority(&id);
                ProviderInfo {
                    id,
                    name,
                    provider_type,
                    icon_slug,
                    is_enabled: is_enabled == 1,
                    display_priority,
                }
            })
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
    ) -> Result<ProviderInfo, EngineError> {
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

            let display_priority = shared::models::canonical_display_priority(&id);
            ProviderInfo {
                id,
                name: name.to_string(),
                provider_type: ptype,
                is_enabled: is_enabled == 1,
                icon_slug: final_icon,
                display_priority,
            }
        } else {
            let canonical_opt = crate::pure::ProviderNormalizer::normalize(name);
            let canonical_slug = canonical_opt.as_ref().map(|c| c.slug.as_str());
            let canonical_name = canonical_opt.as_ref().map(|c| c.name.as_str());

            let matching_provider: Option<(String, String, String, Option<String>, i64)> =
                sqlx::query_as(
                    r#"
                    SELECT
                        p.id,
                        p.name,
                        p.provider_type,
                        p.icon_slug,
                        COALESCE(s.is_enabled, CASE WHEN p.provider_type = 'dynamic' THEN 0 ELSE 1 END) as is_enabled
                    FROM all_providers p
                    LEFT JOIN user_subscriptions s ON p.id = s.provider_id
                    WHERE p.id = ? OR p.id = ? OR lower(p.name) = lower(?) OR lower(p.name) = lower(?)
                    LIMIT 1
                    "#,
                )
                .bind(canonical_slug.unwrap_or(name))
                .bind(name)
                .bind(canonical_name.unwrap_or(name))
                .bind(name)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            if let Some((id, existing_name, ptype, existing_icon, is_enabled)) = matching_provider {
                let final_icon = icon_slug.map(|s| s.to_string()).or(existing_icon);

                sqlx::query(
                    r#"
                    INSERT OR REPLACE INTO provider_external_ids (provider_id, source, external_id)
                    VALUES (?, ?, ?)
                    "#,
                )
                .bind(&id)
                .bind(source_str)
                .bind(external_id)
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

                let display_priority = shared::models::canonical_display_priority(&id);
                ProviderInfo {
                    id,
                    name: existing_name,
                    provider_type: ptype,
                    is_enabled: is_enabled == 1,
                    icon_slug: final_icon,
                    display_priority,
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

                ProviderInfo {
                    id: new_id,
                    name: name.to_string(),
                    provider_type: "dynamic".to_string(),
                    is_enabled: false,
                    icon_slug: icon_slug.map(|s| s.to_string()),
                    display_priority: 100,
                }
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
