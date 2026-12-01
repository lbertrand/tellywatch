use async_trait::async_trait;
use shared::models::{matches_sky_linear_subscription, EngineError, ScheduleItem};
use std::collections::HashSet;

use crate::pure::daily_export::{format_rfc3339, parse_rfc3339_to_timestamp};
use crate::pure::xmltv::{EpgSyncMetadata, XmltvProgramme};
use crate::sqlite::SqliteEngine;
use crate::traits::{EpgStore, WatchProviderCacheStore};

type EpgProgrammeRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<i64>,
    Option<i64>,
    String,
    String,
    String,
    String,
    Option<String>,
);

#[async_trait]
impl EpgStore for SqliteEngine {
    async fn replace_epg_programmes(
        &self,
        source_url: &str,
        programmes: &[XmltvProgramme],
        synced_at: &str,
    ) -> Result<usize, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        sqlx::query("DELETE FROM epg_programmes")
            .execute(&mut *tx)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        for chunk in programmes.chunks(200) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT OR REPLACE INTO epg_programmes (id, channel_id, channel_name, provider_id, title, normalized_title, sub_title, season_number, episode_number, start_utc, stop_utc, uk_air_date, uk_air_time, description) ",
            );
            qb.push_values(chunk, |mut b, p| {
                b.push_bind(&p.id)
                    .push_bind(&p.channel_id)
                    .push_bind(&p.channel_name)
                    .push_bind(&p.provider_id)
                    .push_bind(&p.title)
                    .push_bind(&p.normalized_title)
                    .push_bind(&p.sub_title)
                    .push_bind(p.season_number.map(|n| n as i64))
                    .push_bind(p.episode_number.map(|n| n as i64))
                    .push_bind(&p.start_utc)
                    .push_bind(&p.stop_utc)
                    .push_bind(&p.uk_air_date)
                    .push_bind(&p.uk_air_time)
                    .push_bind(&p.description);
            });
            qb.build()
                .execute(&mut *tx)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }

        sqlx::query(
            "INSERT INTO epg_sync_metadata (id, source_url, last_synced_at, programme_count) \
             VALUES (1, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET \
               source_url = excluded.source_url, \
               last_synced_at = excluded.last_synced_at, \
               programme_count = excluded.programme_count",
        )
        .bind(source_url)
        .bind(synced_at)
        .bind(programmes.len() as i64)
        .execute(&mut *tx)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(programmes.len())
    }

    async fn get_epg_sync_metadata(&self) -> Result<Option<EpgSyncMetadata>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let row: Option<(String, String, i64)> = sqlx::query_as(
            "SELECT source_url, last_synced_at, programme_count FROM epg_sync_metadata WHERE id = 1",
        )
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(row.map(|(source_url, last_synced_at, programme_count)| EpgSyncMetadata {
            source_url,
            last_synced_at,
            programme_count: programme_count.max(0) as u64,
        }))
    }

    async fn get_active_epg_programmes(
        &self,
        min_uk_date: &str,
    ) -> Result<Vec<XmltvProgramme>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let rows: Vec<EpgProgrammeRow> = sqlx::query_as(
            "SELECT id, channel_id, channel_name, provider_id, title, normalized_title, sub_title, \
             season_number, episode_number, start_utc, stop_utc, uk_air_date, uk_air_time, description \
             FROM epg_programmes WHERE uk_air_date >= ? ORDER BY uk_air_date ASC, uk_air_time ASC",
        )
        .bind(min_uk_date)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    channel_id,
                    channel_name,
                    provider_id,
                    title,
                    normalized_title,
                    sub_title,
                    season_number,
                    episode_number,
                    start_utc,
                    stop_utc,
                    uk_air_date,
                    uk_air_time,
                    description,
                )| XmltvProgramme {
                    id,
                    channel_id,
                    channel_name,
                    provider_id,
                    title,
                    normalized_title,
                    sub_title,
                    season_number: season_number.and_then(|n| u32::try_from(n).ok()),
                    episode_number: episode_number.and_then(|n| u32::try_from(n).ok()),
                    start_utc,
                    stop_utc,
                    uk_air_date,
                    uk_air_time,
                    description,
                },
            )
            .collect())
    }

    async fn get_epg_schedule_items(&self) -> Result<Vec<ScheduleItem>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let enabled_rows: Vec<String> =
            sqlx::query_scalar("SELECT provider_id FROM user_subscriptions WHERE is_enabled = 1")
                .fetch_all(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let enabled_set: HashSet<String> = enabled_rows.into_iter().collect();

        let (min_date,): (String,) = sqlx::query_as("SELECT DATE('now', '-1 days')")
            .fetch_one(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let programmes = self.get_active_epg_programmes(&min_date).await?;
        let mut items = Vec::new();
        for p in programmes {
            if !matches_sky_linear_subscription(&p.provider_id, &enabled_set) {
                continue;
            }
            let is_free = matches!(
                p.provider_id.as_str(),
                "bbc_iplayer" | "itvx" | "channel4" | "channel5"
            );
            let candidates: Vec<(String, String, Option<String>)> = sqlx::query_as(
                "SELECT id, title, poster_url FROM shows \
                 WHERE REPLACE(REPLACE(LOWER(TRIM(title)), '.', ''), '''', '') = ? \
                    OR REPLACE(REPLACE(LOWER(TRIM(original_title)), '.', ''), '''', '') = ?",
            )
            .bind(&p.normalized_title)
            .bind(&p.normalized_title)
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

            let mut show_id: Option<String> = None;
            let mut poster_url: Option<String> = None;
            let mut season_number = p.season_number.unwrap_or(1);
            let mut episode_number = p.episode_number.unwrap_or(1);
            let mut episode_title = p
                .sub_title
                .clone()
                .unwrap_or_else(|| "TBA".to_string());

            if let (Some(s), Some(e)) = (p.season_number, p.episode_number) {
                if s > 0 && !candidates.is_empty() {
                    let mut picked: Option<(String, Option<String>)> = None;
                    for (cid, _ctitle, cposter) in &candidates {
                        let has_ep: Option<(i64,)> = sqlx::query_as(
                            "SELECT 1 FROM episodes WHERE show_id = ? AND season_number = ? AND episode_number = ? LIMIT 1",
                        )
                        .bind(cid)
                        .bind(i64::from(s))
                        .bind(i64::from(e))
                        .fetch_optional(&pool)
                        .await
                        .unwrap_or(None);
                        if has_ep.is_some() {
                            picked = Some((cid.clone(), cposter.clone()));
                            break;
                        }
                    }
                    if picked.is_none() && candidates.len() == 1 {
                        picked = Some((candidates[0].0.clone(), candidates[0].2.clone()));
                    }
                    if let Some((sid, poster)) = picked {
                        show_id = Some(sid);
                        poster_url = poster;
                    }
                }
            } else if !candidates.is_empty() {
                let norm_sub = p
                    .sub_title
                    .as_deref()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| {
                        !s.is_empty()
                            && !s.starts_with("episode ")
                            && s != "tba"
                            && s != "pilot"
                    });

                for (cid, ctitle, cposter) in &candidates {
                    let ep_rows: Vec<(i64, i64, String, Option<String>)> = sqlx::query_as(
                        "SELECT season_number, episode_number, name, overview FROM episodes \
                         WHERE show_id = ? AND season_number > 0",
                    )
                    .bind(cid)
                    .fetch_all(&pool)
                    .await
                    .unwrap_or_default();

                    let mut matched_ep: Option<(u32, u32, String)> = None;
                    if let Some(ref sub) = norm_sub {
                        let sub_matches: Vec<(u32, u32, String)> = ep_rows
                            .iter()
                            .filter_map(|(s, e, name, _)| {
                                if name.trim().to_ascii_lowercase() == *sub {
                                    Some((*s as u32, *e as u32, name.clone()))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        if sub_matches.len() == 1 {
                            matched_ep = Some(sub_matches[0].clone());
                        }
                    }

                    if matched_ep.is_none() {
                        if let Some(ref desc) = p.description {
                            let overviews: Vec<(u32, u32, &str)> = ep_rows
                                .iter()
                                .filter_map(|(s, e, _, ov)| {
                                    ov.as_deref()
                                        .map(str::trim)
                                        .filter(|t| !t.is_empty())
                                        .map(|t| (*s as u32, *e as u32, t))
                                })
                                .collect();
                            if let Some((ms, me)) =
                                crate::pure::xmltv::match_epg_description_to_episode(
                                    desc,
                                    Some(ctitle.as_str()),
                                    &overviews,
                                )
                            {
                                let mname = ep_rows
                                    .iter()
                                    .find(|(s, e, _, _)| *s as u32 == ms && *e as u32 == me)
                                    .map(|(_, _, n, _)| n.clone())
                                    .unwrap_or_else(|| format!("Episode {me}"));
                                matched_ep = Some((ms, me, mname));
                            }
                        }
                    }

                    if let Some((ms, me, mname)) = matched_ep {
                        show_id = Some(cid.clone());
                        poster_url = cposter.clone();
                        season_number = ms;
                        episode_number = me;
                        episode_title = mname;
                        break;
                    }
                }
            }

            items.push(ScheduleItem {
                id: p.id,
                show_title: p.title,
                episode_title,
                season_number,
                episode_number,
                air_date: p.uk_air_date,
                air_time: p.uk_air_time,
                provider_id: p.provider_id.clone(),
                provider_name: shared::models::canonical_provider_display_name(&p.provider_id)
                    .unwrap_or(&p.channel_name)
                    .to_string(),
                is_free_to_air: is_free,
                deep_link: None,
                poster_url,
                description: p.description,
                network_name: Some(p.channel_name),
                show_id,
            });
        }
        Ok(items)
    }

    async fn prune_expired_epg_programmes(
        &self,
        cutoff_uk_date: &str,
    ) -> Result<u64, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let res = sqlx::query("DELETE FROM epg_programmes WHERE uk_air_date < ?")
            .bind(cutoff_uk_date)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(res.rows_affected())
    }
}

#[async_trait]
impl WatchProviderCacheStore for SqliteEngine {
    async fn upsert_watch_provider_cache(
        &self,
        show_id: &str,
        season_number: i32,
        region: &str,
        provider_ids: &[String],
        raw_provider_names: &[String],
        fetched_at: &str,
    ) -> Result<(), EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let ids_json = serde_json::to_string(provider_ids)
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let names_json = serde_json::to_string(raw_provider_names)
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        sqlx::query(
            "INSERT INTO show_watch_provider_cache (show_id, season_number, region, provider_ids, raw_provider_names, fetched_at) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON CONFLICT(show_id, season_number, region) DO UPDATE SET \
               provider_ids = excluded.provider_ids, \
               raw_provider_names = excluded.raw_provider_names, \
               fetched_at = excluded.fetched_at",
        )
        .bind(show_id)
        .bind(season_number)
        .bind(region.trim().to_uppercase())
        .bind(ids_json)
        .bind(names_json)
        .bind(fetched_at)
        .execute(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        Ok(())
    }

    async fn get_fresh_watch_provider_cache(
        &self,
        show_id: &str,
        season_number: i32,
        region: &str,
        max_age_secs: u64,
    ) -> Result<Option<(Vec<String>, Vec<String>)>, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let row: Option<(String, String, String)> = sqlx::query_as(
            "SELECT provider_ids, raw_provider_names, fetched_at \
             FROM show_watch_provider_cache \
             WHERE show_id = ? AND season_number = ? AND UPPER(region) = ?",
        )
        .bind(show_id)
        .bind(season_number)
        .bind(region.trim().to_uppercase())
        .fetch_optional(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let Some((ids_json, names_json, fetched_at)) = row else {
            return Ok(None);
        };

        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let Some(fetched_secs) = parse_rfc3339_to_timestamp(&fetched_at) else {
            let _ = format_rfc3339(now_secs);
            return Ok(None);
        };

        if now_secs.saturating_sub(fetched_secs) > max_age_secs {
            return Ok(None);
        }

        let ids: Vec<String> = serde_json::from_str(&ids_json).unwrap_or_default();
        let names: Vec<String> = serde_json::from_str(&names_json).unwrap_or_default();
        Ok(Some((ids, names)))
    }
}
