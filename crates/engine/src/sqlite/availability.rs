use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared::models::{
    matches_sky_linear_subscription, matches_subscription, EngineError, NextEpisodeAirInfo,
    ShowAvailability,
};
use sqlx::{Pool, Sqlite};

use crate::pure::availability::{
    uk_today_date_string, EpgFact, EpisodeFact, ScheduleFact, ShowAvailabilityInput,
    ShowAvailabilityResolver,
};
use crate::pure::xmltv::{epg_titles_match, normalize_epg_title, XmltvProgramme};
use crate::sqlite::details_mapping::parse_next_episode;
use crate::sqlite::SqliteEngine;
use crate::traits::{EpgStore, ShowAvailabilityStore};

type ShowMetaRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

type ScheduleQueryRow = (
    Option<String>,
    String,
    i64,
    i64,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
);

#[async_trait]
impl ShowAvailabilityStore for SqliteEngine {
    async fn get_show_availability(&self, show_id: &str) -> Result<ShowAvailability, EngineError> {
        let pool = self.acquire_watchlist_pool().await?;
        let target_id = self.resolve_show_id(&pool, show_id).await?;
        let mut batch = self
            .get_show_availability_batch(std::slice::from_ref(&target_id))
            .await?;
        Ok(batch
            .remove(&target_id)
            .unwrap_or_else(|| ShowAvailability {
                show_id: target_id,
                ..Default::default()
            }))
    }

    async fn get_show_availability_batch(
        &self,
        show_ids: &[String],
    ) -> Result<HashMap<String, ShowAvailability>, EngineError> {
        let mut unique_ids: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for id in show_ids {
            let trimmed = id.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
                unique_ids.push(trimmed.to_string());
            }
        }
        if unique_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let pool = self.acquire_watchlist_pool().await?;
        let enabled_rows: Vec<String> =
            sqlx::query_scalar("SELECT provider_id FROM user_subscriptions WHERE is_enabled = 1")
                .fetch_all(&pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        let enabled_subscriptions: HashSet<String> = enabled_rows.into_iter().collect();

        let uk_today = uk_today_date_string();
        let (epg_min_date,): (String,) = sqlx::query_as("SELECT DATE('now', '-2 days')")
            .fetch_one(&pool)
            .await
            .unwrap_or_else(|_| (uk_today.clone(),));
        let active_epg = self
            .get_active_epg_programmes(&epg_min_date)
            .await
            .unwrap_or_default();
        let mut epg_by_norm_title: HashMap<String, Vec<usize>> = HashMap::new();
        for (idx, prog) in active_epg.iter().enumerate() {
            epg_by_norm_title
                .entry(prog.normalized_title.clone())
                .or_default()
                .push(idx);
        }

        let mut results = HashMap::with_capacity(unique_ids.len());

        for chunk in unique_ids.chunks(200) {
            let inputs = self
                .load_availability_inputs_chunk(
                    &pool,
                    chunk,
                    &enabled_subscriptions,
                    &active_epg,
                    &epg_by_norm_title,
                )
                .await?;
            for (id, input) in inputs {
                let resolved = ShowAvailabilityResolver::resolve(&input, &uk_today);
                results.insert(id, resolved);
            }
        }

        Ok(results)
    }
}

impl SqliteEngine {
    async fn load_availability_inputs_chunk(
        &self,
        pool: &Pool<Sqlite>,
        ids: &[String],
        enabled_subscriptions: &HashSet<String>,
        active_epg: &[XmltvProgramme],
        epg_by_norm_title: &HashMap<String, Vec<usize>>,
    ) -> Result<HashMap<String, ShowAvailabilityInput>, EngineError> {
        let mut inputs: HashMap<String, ShowAvailabilityInput> = HashMap::with_capacity(ids.len());
        for id in ids {
            inputs.insert(
                id.clone(),
                ShowAvailabilityInput {
                    show_id: id.clone(),
                    enabled_subscriptions: enabled_subscriptions.clone(),
                    ..Default::default()
                },
            );
        }

        // 1. Load core show + show_details metadata
        let mut shows_qb = sqlx::QueryBuilder::<Sqlite>::new(
            "SELECT s.id, COALESCE(NULLIF(TRIM(s.title), ''), s.id), \
             COALESCE(sd.original_title, s.original_title), \
             COALESCE(sd.origin_country, s.origin_country), \
             COALESCE(sd.original_network, s.original_network), \
             sd.status, s.provider_ids, \
             sd.next_episode_to_air, sd.next_episode_season, sd.next_episode_number, \
             sd.next_episode_name, sd.next_episode_air_date \
             FROM shows s \
             LEFT JOIN show_details sd ON sd.show_id = s.id \
             WHERE s.id IN (",
        );
        {
            let mut separated = shows_qb.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        shows_qb.push(")");

        let show_rows: Vec<ShowMetaRow> = shows_qb
            .build_query_as()
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let mut title_to_ids: HashMap<String, Vec<String>> = HashMap::new();
        for (
            id,
            title,
            original_title,
            origin_country,
            original_network,
            status,
            provider_ids_json,
            next_json,
            next_season,
            next_number,
            next_name,
            next_air_date,
        ) in show_rows
        {
            let normalized_title = title.trim().to_ascii_lowercase();
            if !normalized_title.is_empty() {
                title_to_ids
                    .entry(normalized_title)
                    .or_default()
                    .push(id.clone());
            }

            let parsed_provider_ids: Vec<String> = provider_ids_json
                .as_deref()
                .and_then(|json| serde_json::from_str::<Vec<String>>(json).ok())
                .unwrap_or_default();

            let tmdb_next_episode: Option<NextEpisodeAirInfo> = parse_next_episode(
                next_json,
                next_season,
                next_number,
                next_name,
                next_air_date,
            );

            // Match active UK XMLTV EPG programmes by normalized title (or fuzzy fallback)
            let mut matched_epg_facts: Vec<EpgFact> = Vec::new();
            if !active_epg.is_empty() {
                let mut matched_indices: Vec<usize> = Vec::new();
                let mut seen_epg_idx: HashSet<usize> = HashSet::new();
                let candidate_titles: Vec<&str> = std::iter::once(title.as_str())
                    .chain(original_title.as_deref())
                    .filter(|t| !t.trim().is_empty())
                    .collect();

                for cand in &candidate_titles {
                    let norm = normalize_epg_title(cand);
                    if let Some(idxs) = epg_by_norm_title.get(&norm) {
                        for &idx in idxs {
                            if seen_epg_idx.insert(idx) {
                                matched_indices.push(idx);
                            }
                        }
                    }
                }
                if matched_indices.is_empty() {
                    for (idx, prog) in active_epg.iter().enumerate() {
                        if candidate_titles
                            .iter()
                            .any(|cand| epg_titles_match(cand, &prog.title))
                            && seen_epg_idx.insert(idx)
                        {
                            matched_indices.push(idx);
                        }
                    }
                }
                for idx in matched_indices {
                    let p = &active_epg[idx];
                    matched_epg_facts.push(EpgFact {
                        channel_name: p.channel_name.clone(),
                        provider_id: p.provider_id.clone(),
                        season_number: p.season_number,
                        episode_number: p.episode_number,
                        sub_title: p.sub_title.clone(),
                        description: p.description.clone(),
                        uk_air_date: p.uk_air_date.clone(),
                        uk_air_time: p.uk_air_time.clone(),
                        is_enabled: matches_sky_linear_subscription(
                            &p.provider_id,
                            enabled_subscriptions,
                        ),
                    });
                }
            }

            if let Some(entry) = inputs.get_mut(&id) {
                entry.show_title = Some(title);
                entry.origin_country = origin_country;
                entry.original_network = original_network;
                entry.status = status;
                entry.gb_providers = parsed_provider_ids;
                entry.tmdb_next_episode = tmdb_next_episode;
                entry.uk_epg = matched_epg_facts;
            }
        }

        // 2. Load GB show_providers rows (prepend/merge before fallback provider_ids)
        let mut prov_qb = sqlx::QueryBuilder::<Sqlite>::new(
            "SELECT show_id, provider_id FROM show_providers \
             WHERE UPPER(COALESCE(region, 'GB')) IN ('GB', 'UK') AND show_id IN (",
        );
        {
            let mut separated = prov_qb.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        prov_qb.push(") ORDER BY rowid ASC");

        let prov_rows: Vec<(String, String)> = prov_qb
            .build_query_as()
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        for (show_id, provider_id) in prov_rows {
            if let Some(entry) = inputs.get_mut(&show_id) {
                if !entry.gb_providers.contains(&provider_id) {
                    entry.gb_providers.push(provider_id);
                }
            }
        }

        // 2b. Load season-level TMDB watch_provider_cache rows (season_number > 0, GB/UK)
        let mut season_prov_qb = sqlx::QueryBuilder::<Sqlite>::new(
            "SELECT show_id, season_number, provider_ids FROM show_watch_provider_cache \
             WHERE season_number > 0 AND UPPER(region) IN ('GB', 'UK') AND show_id IN (",
        );
        {
            let mut separated = season_prov_qb.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        season_prov_qb.push(")");

        let season_prov_rows: Vec<(String, i64, String)> = season_prov_qb
            .build_query_as()
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        for (show_id, season_num, provider_ids_json) in season_prov_rows {
            if let Ok(sn) = u32::try_from(season_num) {
                if let Ok(pids) = serde_json::from_str::<Vec<String>>(&provider_ids_json) {
                    if let Some(entry) = inputs.get_mut(&show_id) {
                        entry.season_gb_providers.insert(sn, pids);
                    }
                }
            }
        }

        // 3. Load watched episodes (regular seasons > 0 only)
        let mut watched_qb = sqlx::QueryBuilder::<Sqlite>::new(
            "SELECT show_id, season_number, episode_number FROM user_watch_history \
             WHERE season_number > 0 AND show_id IN (",
        );
        {
            let mut separated = watched_qb.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        watched_qb.push(")");

        let watched_rows: Vec<(String, i64, i64)> = watched_qb
            .build_query_as()
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let watched_set: HashSet<(String, u32, u32)> = watched_rows
            .into_iter()
            .filter_map(|(sid, s, e)| {
                if s > 0 && e >= 0 {
                    Some((sid, s as u32, e as u32))
                } else {
                    None
                }
            })
            .collect();

        // 4. Load regular episodes (season_number > 0)
        let mut ep_qb = sqlx::QueryBuilder::<Sqlite>::new(
            "SELECT show_id, season_number, episode_number, name, air_date, overview FROM episodes \
             WHERE season_number > 0 AND show_id IN (",
        );
        {
            let mut separated = ep_qb.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        ep_qb.push(") ORDER BY show_id ASC, season_number ASC, episode_number ASC");

        type EpisodeMetaRow = (String, i64, i64, String, Option<String>, Option<String>);
        let episode_rows: Vec<EpisodeMetaRow> = ep_qb
            .build_query_as()
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        for (show_id, s, e, name, air_date, overview) in episode_rows {
            if s <= 0 || e < 0 {
                continue;
            }
            let s_u32 = s as u32;
            let e_u32 = e as u32;
            let watched = watched_set.contains(&(show_id.clone(), s_u32, e_u32));
            if let Some(entry) = inputs.get_mut(&show_id) {
                entry.episodes.push(EpisodeFact {
                    season_number: s_u32,
                    episode_number: e_u32,
                    name,
                    air_date,
                    overview,
                    watched,
                });
            }
        }

        // 5. Load UK schedule_items (regular seasons > 0, matching show_id or title)
        let title_keys: Vec<String> = title_to_ids.keys().cloned().collect();
        let mut sched_qb = sqlx::QueryBuilder::<Sqlite>::new(
            "SELECT show_id, show_title, season_number, episode_number, episode_title, \
             air_date, air_time, provider_id, network_name \
             FROM schedule_items WHERE season_number > 0 AND (show_id IN (",
        );
        {
            let mut separated = sched_qb.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        sched_qb.push(")");
        if !title_keys.is_empty() {
            sched_qb.push(" OR LOWER(TRIM(show_title)) IN (");
            let mut separated = sched_qb.separated(", ");
            for t in &title_keys {
                separated.push_bind(t);
            }
            sched_qb.push(")");
        }
        sched_qb.push(") ORDER BY air_date ASC, air_time ASC");

        let sched_rows: Vec<ScheduleQueryRow> = sched_qb
            .build_query_as()
            .fetch_all(pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

        let chunk_id_set: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut seen_sched_keys: HashSet<(String, u32, u32, String, String)> = HashSet::new();

        for (
            row_show_id,
            row_show_title,
            season_number,
            episode_number,
            episode_title,
            air_date,
            air_time,
            provider_id,
            network_name,
        ) in sched_rows
        {
            if season_number <= 0 || episode_number < 0 {
                continue;
            }
            let s_u32 = season_number as u32;
            let e_u32 = episode_number as u32;
            let is_enabled = matches_subscription(&provider_id, enabled_subscriptions);

            let mut target_ids: Vec<String> = Vec::new();
            if let Some(ref sid) = row_show_id {
                if chunk_id_set.contains(sid.as_str()) {
                    target_ids.push(sid.clone());
                }
            }
            if target_ids.is_empty() {
                let norm_title = row_show_title.trim().to_ascii_lowercase();
                if let Some(matched) = title_to_ids.get(&norm_title) {
                    target_ids.extend(matched.iter().cloned());
                }
            }

            let fact = ScheduleFact {
                season_number: s_u32,
                episode_number: e_u32,
                episode_title,
                air_date,
                air_time,
                provider_id,
                network_name,
                is_enabled,
            };

            for tid in target_ids {
                let dedup_key = (
                    tid.clone(),
                    s_u32,
                    e_u32,
                    fact.provider_id.clone(),
                    fact.air_date.clone(),
                );
                if seen_sched_keys.insert(dedup_key) {
                    if let Some(entry) = inputs.get_mut(&tid) {
                        entry.uk_schedule.push(fact.clone());
                    }
                }
            }
        }

        Ok(inputs)
    }
}
