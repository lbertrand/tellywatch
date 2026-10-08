use shared::models::{EngineError, ExternalProviderSource, ProviderInfo};
use sqlx::{Pool, Sqlite};

/// Upserts a single provider mapped to an external ID and region.
pub async fn upsert_provider_with_external_id_impl(
    pool: &Pool<Sqlite>,
    source: ExternalProviderSource,
    external_id: &str,
    name: &str,
    icon_slug: Option<&str>,
    region: &str,
) -> Result<ProviderInfo, EngineError> {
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
            UPDATE provider_external_ids
            SET raw_name = ?
            WHERE source = ? AND external_id = ?
            "#,
        )
        .bind(name)
        .bind(source_str)
        .bind(external_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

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
                INSERT INTO provider_external_ids (provider_id, source, external_id, raw_name)
                VALUES (?, ?, ?, ?)
                ON CONFLICT(source, external_id) DO UPDATE SET
                    provider_id = excluded.provider_id,
                    raw_name = excluded.raw_name
                "#,
            )
            .bind(&id)
            .bind(source_str)
            .bind(external_id)
            .bind(name)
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
                INSERT INTO provider_external_ids (provider_id, source, external_id, raw_name)
                VALUES (?, ?, ?, ?)
                ON CONFLICT(source, external_id) DO UPDATE SET
                    provider_id = excluded.provider_id,
                    raw_name = excluded.raw_name
                "#,
            )
            .bind(&new_id)
            .bind(source_str)
            .bind(external_id)
            .bind(name)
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

/// Upserts grouped provider families into `all_providers` and preserves all constituent raw variants in `provider_external_ids`.
pub async fn upsert_grouped_providers_impl(
    pool: &Pool<Sqlite>,
    providers: &[crate::pure::GroupedProvider],
    region: &str,
) -> Result<usize, EngineError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

    for group in providers {
        let existing: Option<(String, String)> =
            sqlx::query_as("SELECT id, provider_type FROM all_providers WHERE id = ?")
                .bind(&group.slug)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        if let Some((id, ptype)) = existing {
            let final_name = if ptype == "seeded" || ptype == "subscription" {
                None
            } else {
                Some(&group.name)
            };

            sqlx::query(
                r#"
                UPDATE all_providers
                SET
                    name = COALESCE(?, name),
                    icon_slug = COALESCE(?, icon_slug),
                    display_priority = MIN(display_priority, ?)
                WHERE id = ?
                "#,
            )
            .bind(final_name)
            .bind(group.icon_slug.as_deref())
            .bind(group.display_priority as i64)
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        } else {
            sqlx::query(
                r#"
                INSERT INTO all_providers (id, name, provider_type, icon_slug, display_priority)
                VALUES (?, ?, 'dynamic', ?, ?)
                "#,
            )
            .bind(&group.slug)
            .bind(&group.name)
            .bind(group.icon_slug.as_deref())
            .bind(group.display_priority as i64)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled)
                VALUES (?, 0)
                "#,
            )
            .bind(&group.slug)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        }

        sqlx::query(
            r#"
            INSERT OR IGNORE INTO provider_regions (provider_id, region)
            VALUES (?, ?)
            "#,
        )
        .bind(&group.slug)
        .bind(region)
        .execute(&mut *tx)
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

        for variant in &group.raw_variants {
            sqlx::query(
                r#"
                INSERT INTO provider_external_ids (provider_id, source, external_id, raw_name, display_priority)
                VALUES (?, ?, ?, ?, ?)
                ON CONFLICT(source, external_id) DO UPDATE SET
                    provider_id = excluded.provider_id,
                    raw_name = excluded.raw_name,
                    display_priority = excluded.display_priority
                "#,
            )
            .bind(&group.slug)
            .bind(variant.source.as_str())
            .bind(&variant.external_id)
            .bind(&variant.raw_name)
            .bind(variant.display_priority.map(|p| p as i64))
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        }
    }

    tx.commit()
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

    Ok(providers.len())
}
