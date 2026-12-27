use async_trait::async_trait;
use shared::models::{matches_sky_linear_subscription, EngineError, RawScheduleDrop, ScheduleItem};
use std::collections::{HashMap, HashSet};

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

        Ok(row.map(
            |(source_url, last_synced_at, programme_count)| EpgSyncMetadata {
                source_url,
                last_synced_at,
                programme_count: programme_count.max(0) as u64,
            },
        ))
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
        let enabled_progs: Vec<XmltvProgramme> = programmes
            .into_iter()
            .filter(|p| matches_sky_linear_subscription(&p.provider_id, &enabled_set))
            .collect();
        if enabled_progs.is_empty() {
            return Ok(Vec::new());
        }

        // Batch 1: Load watchlist shows (tiny table) and index by normalized title
        type CandidateShow = (String, String, Option<String>); // (id, title, poster_url)
        let mut candidates_by_norm: HashMap<String, Vec<CandidateShow>> = HashMap::new();
        let insert_candidate = |map: &mut HashMap<String, Vec<CandidateShow>>,
                                id: String,
                                title: String,
                                orig_title: Option<String>,
                                poster: Option<String>| {
            for raw in std::iter::once(title.as_str()).chain(orig_title.as_deref()) {
                let norm = crate::pure::xmltv::normalize_epg_title(raw);
                if norm.is_empty() {
                    continue;
                }
                let list = map.entry(norm).or_default();
                if !list.iter().any(|(cid, _, _)| cid == &id) {
                    list.push((id.clone(), title.clone(), poster.clone()));
                }
            }
        };

        let watchlist_rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT s.id, s.title, s.original_title, s.poster_url \
             FROM watchlist w JOIN shows s ON s.id = w.show_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap_or_default();
        for (id, title, orig, poster) in watchlist_rows {
            insert_candidate(&mut candidates_by_norm, id, title, orig, poster);
        }

        // Batch 2: Indexed lookup in `shows` for remaining enabled EPG titles
        let mut missing_raw_keys: Vec<String> = Vec::new();
        let mut seen_raw_keys: HashSet<String> = HashSet::new();
        for p in &enabled_progs {
            if candidates_by_norm.contains_key(&p.normalized_title) {
                continue;
            }
            let stripped_lower =
                crate::pure::xmltv::strip_epg_title_prefixes(&p.title).to_ascii_lowercase();
            if !stripped_lower.is_empty() && seen_raw_keys.insert(stripped_lower.clone()) {
                missing_raw_keys.push(stripped_lower);
            }
        }

        for key_chunk in missing_raw_keys.chunks(400) {
            let mut title_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                "SELECT id, title, original_title, poster_url FROM shows WHERE LOWER(TRIM(title)) IN (",
            );
            {
                let mut separated = title_qb.separated(", ");
                for k in key_chunk {
                    separated.push_bind(k);
                }
            }
            title_qb.push(")");
            let rows: Vec<(String, String, Option<String>, Option<String>)> = title_qb
                .build_query_as()
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
            for (id, title, orig, poster) in rows {
                insert_candidate(&mut candidates_by_norm, id, title, orig, poster);
            }

            let mut orig_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                "SELECT id, title, original_title, poster_url FROM shows WHERE LOWER(TRIM(original_title)) IN (",
            );
            {
                let mut separated = orig_qb.separated(", ");
                for k in key_chunk {
                    separated.push_bind(k);
                }
            }
            orig_qb.push(")");
            let orig_rows: Vec<(String, String, Option<String>, Option<String>)> = orig_qb
                .build_query_as()
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
            for (id, title, orig, poster) in orig_rows {
                insert_candidate(&mut candidates_by_norm, id, title, orig, poster);
            }
        }

        // Batch 3: Load episodes once for all candidate shows actually referenced by enabled EPG items
        let mut matched_show_ids: Vec<String> = Vec::new();
        let mut seen_show_ids: HashSet<String> = HashSet::new();
        for p in &enabled_progs {
            if let Some(cands) = candidates_by_norm.get(&p.normalized_title) {
                for (cid, _, _) in cands {
                    if seen_show_ids.insert(cid.clone()) {
                        matched_show_ids.push(cid.clone());
                    }
                }
            }
        }

        type EpRow = (u32, u32, String, Option<String>);
        let mut episodes_by_show: HashMap<String, Vec<EpRow>> = HashMap::new();
        for id_chunk in matched_show_ids.chunks(200) {
            let mut ep_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                "SELECT show_id, season_number, episode_number, name, overview FROM episodes \
                 WHERE season_number > 0 AND show_id IN (",
            );
            {
                let mut separated = ep_qb.separated(", ");
                for id in id_chunk {
                    separated.push_bind(id);
                }
            }
            ep_qb.push(")");
            let ep_rows: Vec<(String, i64, i64, String, Option<String>)> = ep_qb
                .build_query_as()
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
            for (sid, s, e, name, ov) in ep_rows {
                if s > 0 && e >= 0 {
                    episodes_by_show
                        .entry(sid)
                        .or_default()
                        .push((s as u32, e as u32, name, ov));
                }
            }
        }

        let mut items = Vec::with_capacity(enabled_progs.len());
        for p in enabled_progs {
            let is_free = matches!(
                p.provider_id.as_str(),
                "bbc_iplayer" | "itvx" | "channel4" | "channel5"
            );
            let candidates = candidates_by_norm
                .get(&p.normalized_title)
                .map(Vec::as_slice)
                .unwrap_or(&[]);

            let mut show_id: Option<String> = None;
            let mut poster_url: Option<String> = None;
            let mut season_number = p.season_number.unwrap_or(1);
            let mut episode_number = p.episode_number.unwrap_or(1);
            let mut episode_title = p.sub_title.clone().unwrap_or_else(|| "TBA".to_string());

            if let (Some(s), Some(e)) = (p.season_number, p.episode_number) {
                if s > 0 && !candidates.is_empty() {
                    let mut picked: Option<(String, Option<String>)> = None;
                    for (cid, _ctitle, cposter) in candidates {
                        let has_ep = episodes_by_show.get(cid).is_some_and(|eps| {
                            eps.iter().any(|(es, ee, _, _)| *es == s && *ee == e)
                        });
                        if has_ep {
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
                        !s.is_empty() && !s.starts_with("episode ") && s != "tba" && s != "pilot"
                    });

                for (cid, ctitle, cposter) in candidates {
                    let ep_rows = episodes_by_show.get(cid).map(Vec::as_slice).unwrap_or(&[]);

                    let mut matched_ep: Option<(u32, u32, String)> = None;
                    if let Some(ref sub) = norm_sub {
                        let sub_matches: Vec<(u32, u32, String)> = ep_rows
                            .iter()
                            .filter_map(|(s, e, name, _)| {
                                if name.trim().to_ascii_lowercase() == *sub {
                                    Some((*s, *e, name.clone()))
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
                            let titles: Vec<(u32, u32, &str)> = ep_rows
                                .iter()
                                .map(|(s, e, name, _)| (*s, *e, name.as_str()))
                                .collect();
                            if let Some((ms, me)) =
                                crate::pure::xmltv::match_epg_description_title_to_episode(
                                    desc, &titles,
                                )
                            {
                                let mname = ep_rows
                                    .iter()
                                    .find(|(s, e, _, _)| *s == ms && *e == me)
                                    .map(|(_, _, n, _)| n.clone())
                                    .unwrap_or_else(|| format!("Episode {me}"));
                                matched_ep = Some((ms, me, mname));
                            }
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
                                        .map(|t| (*s, *e, t))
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
                                    .find(|(s, e, _, _)| *s == ms && *e == me)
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
        if !items.is_empty() {
            let watched = self.load_watched_episodes_set().await;
            let ignored = self.load_ignored_filter().await;
            if !watched.is_empty() || !ignored.is_empty() {
                items.retain(|item| {
                    let is_watched = item.season_number > 0
                        && item.episode_number > 0
                        && item.show_id.as_deref().is_some_and(|sid| {
                            watched.contains(&(
                                sid.to_string(),
                                item.season_number,
                                item.episode_number,
                            ))
                        });
                    !is_watched && !ignored.is_ignored(item.show_id.as_deref(), &item.show_title)
                });
            }
        }
        Ok(items)
    }

    async fn prune_expired_epg_programmes(&self, cutoff_uk_date: &str) -> Result<u64, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let res = sqlx::query("DELETE FROM epg_programmes WHERE uk_air_date < ?")
            .bind(cutoff_uk_date)
            .execute(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        Ok(res.rows_affected())
    }
}

impl SqliteEngine {
    /// Queries `epg_programmes` in `[start_date, start_date + window_days]` for verified
    /// `(show_id, season_number > 0, episode_number > 0)` episodes, excluding old syndication reruns.
    pub(crate) async fn get_verified_epg_dashboard_drops(
        &self,
        start_date: &str,
        window_days: u32,
        premieres_only: bool,
        enabled_providers: &HashSet<String>,
    ) -> Result<Vec<RawScheduleDrop>, EngineError> {
        if enabled_providers.is_empty() {
            return Ok(Vec::new());
        }

        let pool = self.acquire_watchlist_pool().await?;
        let window_mod = format!("+{window_days} days");

        let rows: Vec<EpgProgrammeRow> = sqlx::query_as(
            "SELECT id, channel_id, channel_name, provider_id, title, normalized_title, sub_title, \
             season_number, episode_number, start_utc, stop_utc, uk_air_date, uk_air_time, description \
             FROM epg_programmes \
             WHERE uk_air_date >= ? AND uk_air_date <= DATE(?, ?) \
             ORDER BY uk_air_date ASC, uk_air_time ASC",
        )
        .bind(start_date)
        .bind(start_date)
        .bind(&window_mod)
        .fetch_all(&pool)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let enabled_progs: Vec<XmltvProgramme> = rows
            .into_iter()
            .filter(|row| matches_sky_linear_subscription(&row.3, enabled_providers))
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
            .collect();

        if enabled_progs.is_empty() {
            return Ok(Vec::new());
        }

        let (rerun_cutoff,): (String,) = sqlx::query_as("SELECT DATE(?, '-540 days')")
            .bind(start_date)
            .fetch_one(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        type CandidateShow = (String, String, Option<String>);
        let mut candidates_by_norm: HashMap<String, Vec<CandidateShow>> = HashMap::new();
        let insert_candidate = |map: &mut HashMap<String, Vec<CandidateShow>>,
                                id: String,
                                title: String,
                                orig_title: Option<String>,
                                poster: Option<String>| {
            for raw in std::iter::once(title.as_str()).chain(orig_title.as_deref()) {
                let norm = crate::pure::xmltv::normalize_epg_title(raw);
                if norm.is_empty() {
                    continue;
                }
                let list = map.entry(norm).or_default();
                if !list.iter().any(|(cid, _, _)| cid == &id) {
                    list.push((id.clone(), title.clone(), poster.clone()));
                }
            }
        };

        let watchlist_rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT s.id, s.title, s.original_title, s.poster_url \
             FROM watchlist w JOIN shows s ON s.id = w.show_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap_or_default();
        for (id, title, orig, poster) in watchlist_rows {
            insert_candidate(&mut candidates_by_norm, id, title, orig, poster);
        }

        let mut missing_raw_keys: Vec<String> = Vec::new();
        let mut seen_raw_keys: HashSet<String> = HashSet::new();
        for p in &enabled_progs {
            if candidates_by_norm.contains_key(&p.normalized_title) {
                continue;
            }
            let stripped_lower =
                crate::pure::xmltv::strip_epg_title_prefixes(&p.title).to_ascii_lowercase();
            if !stripped_lower.is_empty() && seen_raw_keys.insert(stripped_lower.clone()) {
                missing_raw_keys.push(stripped_lower);
            }
        }

        for key_chunk in missing_raw_keys.chunks(400) {
            let mut title_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                "SELECT id, title, original_title, poster_url FROM shows WHERE LOWER(TRIM(title)) IN (",
            );
            {
                let mut separated = title_qb.separated(", ");
                for k in key_chunk {
                    separated.push_bind(k);
                }
            }
            title_qb.push(")");
            let rows: Vec<(String, String, Option<String>, Option<String>)> = title_qb
                .build_query_as()
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
            for (id, title, orig, poster) in rows {
                insert_candidate(&mut candidates_by_norm, id, title, orig, poster);
            }

            let mut orig_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                "SELECT id, title, original_title, poster_url FROM shows WHERE LOWER(TRIM(original_title)) IN (",
            );
            {
                let mut separated = orig_qb.separated(", ");
                for k in key_chunk {
                    separated.push_bind(k);
                }
            }
            orig_qb.push(")");
            let orig_rows: Vec<(String, String, Option<String>, Option<String>)> = orig_qb
                .build_query_as()
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
            for (id, title, orig, poster) in orig_rows {
                insert_candidate(&mut candidates_by_norm, id, title, orig, poster);
            }
        }

        let mut matched_show_ids: Vec<String> = Vec::new();
        let mut seen_show_ids: HashSet<String> = HashSet::new();
        for p in &enabled_progs {
            if let Some(cands) = candidates_by_norm.get(&p.normalized_title) {
                for (cid, _, _) in cands {
                    if seen_show_ids.insert(cid.clone()) {
                        matched_show_ids.push(cid.clone());
                    }
                }
            }
        }

        if matched_show_ids.is_empty() {
            return Ok(Vec::new());
        }

        type EpQueryRow = (String, i64, i64, String, Option<String>, Option<String>);
        type EpDetailRow = (u32, u32, String, Option<String>, Option<String>);
        let mut episodes_by_show: HashMap<String, Vec<EpDetailRow>> = HashMap::new();
        for id_chunk in matched_show_ids.chunks(200) {
            let mut ep_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                "SELECT show_id, season_number, episode_number, name, overview, air_date \
                 FROM episodes WHERE season_number > 0 AND episode_number > 0 AND show_id IN (",
            );
            {
                let mut separated = ep_qb.separated(", ");
                for id in id_chunk {
                    separated.push_bind(id);
                }
            }
            ep_qb.push(")");
            let ep_rows: Vec<EpQueryRow> = ep_qb
                .build_query_as()
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
            for (sid, s, e, name, ov, air_date) in ep_rows {
                if s > 0 && e > 0 {
                    episodes_by_show
                        .entry(sid)
                        .or_default()
                        .push((s as u32, e as u32, name, ov, air_date));
                }
            }
        }

        let mut drops = Vec::new();
        for p in enabled_progs {
            let Some(cands) = candidates_by_norm.get(&p.normalized_title) else {
                continue;
            };

            let mut resolved: Option<(String, String, Option<String>, u32, u32, String)> = None;

            if let (Some(s), Some(e)) = (p.season_number, p.episode_number) {
                if s > 0 && e > 0 {
                    for (cid, ctitle, cposter) in cands {
                        if let Some(ep) = episodes_by_show.get(cid).and_then(|eps| {
                            eps.iter().find(|(es, ee, _, _, _)| *es == s && *ee == e)
                        }) {
                            let is_recent =
                                ep.4.as_deref().is_none_or(|ad| ad >= rerun_cutoff.as_str());
                            if is_recent {
                                resolved = Some((
                                    cid.clone(),
                                    ctitle.clone(),
                                    cposter.clone(),
                                    s,
                                    e,
                                    ep.2.clone(),
                                ));
                                break;
                            }
                        }
                    }
                }
            } else {
                let norm_sub = p
                    .sub_title
                    .as_deref()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| {
                        !s.is_empty() && !s.starts_with("episode ") && s != "tba" && s != "pilot"
                    });

                for (cid, ctitle, cposter) in cands {
                    let ep_rows = episodes_by_show.get(cid).map(Vec::as_slice).unwrap_or(&[]);
                    let mut matched_ep: Option<&EpDetailRow> = None;

                    if let Some(ref sub) = norm_sub {
                        let sub_matches: Vec<&EpDetailRow> = ep_rows
                            .iter()
                            .filter(|(_, _, name, _, _)| name.trim().to_ascii_lowercase() == *sub)
                            .collect();
                        if sub_matches.len() == 1 {
                            matched_ep = Some(sub_matches[0]);
                        }
                    }

                    if matched_ep.is_none() {
                        if let Some(ref desc) = p.description {
                            let titles: Vec<(u32, u32, &str)> = ep_rows
                                .iter()
                                .map(|(s, e, name, _, _)| (*s, *e, name.as_str()))
                                .collect();
                            if let Some((ms, me)) =
                                crate::pure::xmltv::match_epg_description_title_to_episode(
                                    desc, &titles,
                                )
                            {
                                matched_ep =
                                    ep_rows.iter().find(|(s, e, _, _, _)| *s == ms && *e == me);
                            }
                        }
                    }

                    if matched_ep.is_none() {
                        if let Some(ref desc) = p.description {
                            let overviews: Vec<(u32, u32, &str)> = ep_rows
                                .iter()
                                .filter_map(|(s, e, _, ov, _)| {
                                    ov.as_deref()
                                        .map(str::trim)
                                        .filter(|t| !t.is_empty())
                                        .map(|t| (*s, *e, t))
                                })
                                .collect();
                            if let Some((ms, me)) =
                                crate::pure::xmltv::match_epg_description_to_episode(
                                    desc,
                                    Some(ctitle.as_str()),
                                    &overviews,
                                )
                            {
                                matched_ep =
                                    ep_rows.iter().find(|(s, e, _, _, _)| *s == ms && *e == me);
                            }
                        }
                    }

                    if let Some((ms, me, mname, _, mair)) = matched_ep {
                        let is_recent =
                            mair.as_deref().is_none_or(|ad| ad >= rerun_cutoff.as_str());
                        if is_recent {
                            resolved = Some((
                                cid.clone(),
                                ctitle.clone(),
                                cposter.clone(),
                                *ms,
                                *me,
                                mname.clone(),
                            ));
                            break;
                        }
                    }
                }
            }

            let Some((show_id, show_title, poster_url, season_number, episode_number, ep_name)) =
                resolved
            else {
                continue;
            };

            if premieres_only && (season_number != 1 || episode_number != 1) {
                continue;
            }

            let effective_provider_id = if p.provider_id == "sky_tv"
                && !enabled_providers.contains("sky_tv")
                && enabled_providers.contains("now_tv")
            {
                "now_tv".to_string()
            } else {
                p.provider_id.clone()
            };

            let provider_name =
                shared::models::canonical_provider_display_name(&effective_provider_id)
                    .unwrap_or(&p.channel_name)
                    .to_string();

            let is_free_to_air = matches!(
                effective_provider_id.as_str(),
                "bbc_iplayer" | "itvx" | "channel4" | "channel5" | "uktv_play"
            );

            drops.push(RawScheduleDrop {
                id: p.id,
                show_id: Some(show_id),
                show_title,
                episode_title: if ep_name.trim().is_empty() {
                    p.sub_title.unwrap_or_else(|| "TBA".to_string())
                } else {
                    ep_name
                },
                season_number,
                episode_number,
                air_date: p.uk_air_date,
                air_time: if p.uk_air_time.trim().is_empty() {
                    None
                } else {
                    Some(p.uk_air_time)
                },
                provider_id: effective_provider_id,
                provider_name,
                network_name: Some(p.channel_name),
                poster_url,
                is_free_to_air,
            });
        }

        Ok(drops)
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
