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
            COALESCE(s.is_enabled, CASE WHEN p.provider_type IN ('seeded', 'free_to_air') THEN 1 ELSE 0 END) as is_enabled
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

    let canonical_opt = crate::pure::ProviderNormalizer::normalize(name);

    let provider_info = if let Some((id, existing_name, ptype, existing_icon, is_enabled)) = existing {
        if id.len() == 36
            && ptype == "dynamic"
            && canonical_opt
                .as_ref()
                .is_some_and(|c| c.slug != id)
        {
            let canonical = canonical_opt.as_ref().expect("checked above");
            let target_id = &canonical.slug;
            let target_name = &canonical.name;
            let target_icon = icon_slug.or(canonical.icon_slug.as_deref());

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug)
                VALUES (?, ?, 'dynamic', ?)
                "#,
            )
            .bind(target_id)
            .bind(target_name)
            .bind(target_icon)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                UPDATE provider_external_ids
                SET provider_id = ?, raw_name = ?
                WHERE source = ? AND external_id = ?
                "#,
            )
            .bind(target_id)
            .bind(name)
            .bind(source_str)
            .bind(external_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO provider_regions (provider_id, region)
                SELECT ?, region FROM provider_regions WHERE provider_id = ?
                "#,
            )
            .bind(target_id)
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
            .bind(target_id)
            .bind(region)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT INTO user_subscriptions (provider_id, is_enabled)
                SELECT ?, is_enabled FROM user_subscriptions WHERE provider_id = ?
                ON CONFLICT(provider_id) DO UPDATE SET
                    is_enabled = MAX(user_subscriptions.is_enabled, excluded.is_enabled)
                "#,
            )
            .bind(target_id)
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query("UPDATE schedule_items SET provider_id = ? WHERE provider_id = ?")
                .bind(target_id)
                .bind(&id)
                .execute(&mut *tx)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO show_providers (show_id, provider_id, provider_name, icon_slug, url, region)
                SELECT show_id, ?, ?, icon_slug, url, region FROM show_providers WHERE provider_id = ?
                "#,
            )
            .bind(target_id)
            .bind(target_name)
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query("DELETE FROM show_providers WHERE provider_id = ?")
                .bind(&id)
                .execute(&mut *tx)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO season_providers (show_id, season_number, provider_id, provider_name, url, region)
                SELECT show_id, season_number, ?, ?, url, region FROM season_providers WHERE provider_id = ?
                "#,
            )
            .bind(target_id)
            .bind(target_name)
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query("DELETE FROM season_providers WHERE provider_id = ?")
                .bind(&id)
                .execute(&mut *tx)
                .await
                .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                DELETE FROM all_providers
                WHERE id = ?
                  AND NOT EXISTS (SELECT 1 FROM provider_external_ids WHERE provider_id = ?)
                "#,
            )
            .bind(&id)
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            let (t_id, t_name, t_ptype, t_icon, t_enabled): (
                String,
                String,
                String,
                Option<String>,
                i64,
            ) = sqlx::query_as(
                r#"
                SELECT
                    p.id,
                    p.name,
                    p.provider_type,
                    p.icon_slug,
                    COALESCE(s.is_enabled, CASE WHEN p.provider_type IN ('seeded', 'free_to_air') THEN 1 ELSE 0 END) as is_enabled
                FROM all_providers p
                LEFT JOIN user_subscriptions s ON p.id = s.provider_id
                WHERE p.id = ?
                "#,
            )
            .bind(target_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            let display_priority = shared::models::canonical_display_priority(&t_id);
            ProviderInfo {
                id: t_id,
                name: t_name,
                provider_type: t_ptype,
                is_enabled: t_enabled == 1,
                icon_slug: t_icon,
                display_priority,
            }
        } else {
            let final_icon = icon_slug.map(|s| s.to_string()).or(existing_icon);
            let final_name =
                if ptype == "dynamic" && !shared::models::is_curated_uk_provider_id(&id) {
                    name.to_string()
                } else {
                    existing_name
                };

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
            .bind(&final_name)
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
                name: final_name,
                provider_type: ptype,
                is_enabled: is_enabled == 1,
                icon_slug: final_icon,
                display_priority,
            }
        }
    } else {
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
                    COALESCE(s.is_enabled, CASE WHEN p.provider_type IN ('seeded', 'free_to_air') THEN 1 ELSE 0 END) as is_enabled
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
            let new_id = canonical_opt
                .as_ref()
                .map(|c| c.slug.clone())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let new_name = canonical_opt
                .as_ref()
                .map(|c| c.name.as_str())
                .unwrap_or(name);
            let new_icon = icon_slug.or_else(|| {
                canonical_opt
                    .as_ref()
                    .and_then(|c| c.icon_slug.as_deref())
            });

            let new_ptype = if new_id == "channel5" {
                "seeded"
            } else {
                "dynamic"
            };
            let default_enabled: i64 = if new_ptype == "seeded" { 1 } else { 0 };

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug)
                VALUES (?, ?, ?, ?)
                "#,
            )
            .bind(&new_id)
            .bind(new_name)
            .bind(new_ptype)
            .bind(new_icon)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled)
                VALUES (?, ?)
                "#,
            )
            .bind(&new_id)
            .bind(default_enabled)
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

            let display_priority = shared::models::canonical_display_priority(&new_id);
            ProviderInfo {
                id: new_id,
                name: new_name.to_string(),
                provider_type: new_ptype.to_string(),
                is_enabled: default_enabled == 1,
                icon_slug: new_icon.map(|s| s.to_string()),
                display_priority,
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

        if let Some((id, _ptype)) = existing {
            sqlx::query(
                r#"
                UPDATE all_providers
                SET
                    name = ?,
                    icon_slug = COALESCE(?, icon_slug)
                WHERE id = ?
                "#,
            )
            .bind(&group.name)
            .bind(group.icon_slug.as_deref())
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|error| EngineError::DatabaseError(error.to_string()))?;
        } else {
            sqlx::query(
                r#"
                INSERT INTO all_providers (id, name, provider_type, icon_slug)
                VALUES (?, ?, 'dynamic', ?)
                "#,
            )
            .bind(&group.slug)
            .bind(&group.name)
            .bind(group.icon_slug.as_deref())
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

    sqlx::query(
        r#"
        DELETE FROM all_providers
        WHERE length(id) = 36
          AND provider_type = 'dynamic'
          AND id NOT IN (SELECT DISTINCT provider_id FROM provider_external_ids)
          AND id NOT IN (SELECT DISTINCT provider_id FROM schedule_items)
          AND id NOT IN (SELECT DISTINCT provider_id FROM season_providers)
          AND id NOT IN (SELECT DISTINCT provider_id FROM show_providers)
        "#,
    )
    .execute(&mut *tx)
    .await
    .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

    tx.commit()
        .await
        .map_err(|error| EngineError::DatabaseError(error.to_string()))?;

    Ok(providers.len())
}
