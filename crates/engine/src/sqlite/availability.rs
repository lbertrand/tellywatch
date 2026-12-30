use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared::models::{
    matches_sky_linear_subscription, matches_sky_or_now_subscription, matches_subscription,
    EngineError, NextEpisodeAirInfo, ShowAvailability,
};
use sqlx::{Pool, Sqlite};

use crate::pure::availability::{
    uk_today_date_string, EpgFact, EpisodeFact, ScheduleFact, ShowAvailabilityInput,
    ShowAvailabilityResolver,
};
use crate::pure::provider_normalizer::ProviderNormalizer;
use crate::pure::xmltv::epg_lookup_keys;

/// Normalizes display labels from `ShowAvailability.watch_on` into deduplicated canonical provider IDs.
pub(crate) fn provider_ids_from_watch_on(watch_on: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for label in watch_on {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            continue;
        }
        let slug = ProviderNormalizer::normalize(trimmed)
            .map(|c| c.slug)
            .unwrap_or_else(|| trimmed.to_string());
        if seen.insert(slug.to_ascii_lowercase()) {
            result.push(slug);
        }
    }
    result
}
use crate::sqlite::details_mapping::parse_next_episode;
use crate::sqlite::SqliteEngine;
use crate::traits::ShowAvailabilityStore;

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
        let uk_today = uk_today_date_string();

        let enabled_fut = async {
            sqlx::query_scalar::<_, String>(
                "SELECT provider_id FROM user_subscriptions WHERE is_enabled = 1",
            )
            .fetch_all(&pool)
            .await
            .map_err(|e| EngineError::DatabaseError(e.to_string()))
        };
        let epg_min_fut = async {
            let date = sqlx::query_as::<_, (String,)>("SELECT DATE('now', '-2 days')")
                .fetch_one(&pool)
                .await
                .map(|(d,)| d)
                .unwrap_or_else(|_| uk_today.clone());
            Ok::<String, EngineError>(date)
        };

        let (enabled_rows, epg_min_date) = tokio::try_join!(enabled_fut, epg_min_fut)?;
        let enabled_subscriptions =
            std::sync::Arc::new(enabled_rows.into_iter().collect::<HashSet<_>>());

        let mut all_inputs: Vec<(String, ShowAvailabilityInput)> =
            Vec::with_capacity(unique_ids.len());

        if unique_ids.len() <= 200 {
            let chunk_inputs = Self::load_availability_inputs_chunk(
                &pool,
                &unique_ids,
                &enabled_subscriptions,
                &epg_min_date,
            )
            .await?;
            all_inputs.extend(chunk_inputs);
        } else {
            let mut join_set = tokio::task::JoinSet::new();
            for chunk in unique_ids.chunks(200) {
                let pool_c = pool.clone();
                let chunk_vec = chunk.to_vec();
                let subs_c = enabled_subscriptions.clone();
                let min_date_c = epg_min_date.clone();
                join_set.spawn(async move {
                    Self::load_availability_inputs_chunk(&pool_c, &chunk_vec, &subs_c, &min_date_c)
                        .await
                });
            }
            while let Some(res) = join_set.join_next().await {
                let chunk_inputs = res.map_err(|e| {
                    EngineError::DatabaseError(format!("Availability chunk task failed: {e}"))
                })??;
                all_inputs.extend(chunk_inputs);
            }
        }

        let results = tokio::task::spawn_blocking(move || {
            let mut results = HashMap::with_capacity(all_inputs.len());
            for (id, input) in all_inputs {
                let resolved = ShowAvailabilityResolver::resolve(&input, &uk_today);
                results.insert(id, resolved);
            }
            results
        })
        .await
        .map_err(|e| {
            EngineError::DatabaseError(format!("Availability resolve task failed: {e}"))
        })?;

        Ok(results)
    }
}

impl SqliteEngine {
    async fn load_availability_inputs_chunk(
        pool: &Pool<Sqlite>,
        ids: &[String],
        enabled_subscriptions: &HashSet<String>,
        epg_min_date: &str,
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
        let mut show_epg_keys: HashMap<String, Vec<String>> = HashMap::new();
        let mut unique_epg_keys: Vec<String> = Vec::new();
        let mut seen_epg_keys: HashSet<String> = HashSet::new();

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

            let mut keys_for_show: Vec<String> = Vec::new();
            for cand in std::iter::once(title.as_str()).chain(original_title.as_deref()) {
                for key in epg_lookup_keys(cand) {
                    if !keys_for_show.contains(&key) {
                        keys_for_show.push(key.clone());
                    }
                    if seen_epg_keys.insert(key.clone()) {
                        unique_epg_keys.push(key);
                    }
                }
            }
            if !keys_for_show.is_empty() {
                show_epg_keys.insert(id.clone(), keys_for_show);
            }

            if let Some(entry) = inputs.get_mut(&id) {
                entry.show_title = Some(title);
                entry.origin_country = origin_country;
                entry.original_network = original_network;
                entry.status = status;
                entry.gb_providers = parsed_provider_ids;
                entry.tmdb_next_episode = tmdb_next_episode;
            }
        }

        let title_keys: Vec<String> = title_to_ids.keys().cloned().collect();

        // 1b..5b: Execute the 7 independent chunk queries concurrently
        type EpgCacheRow = (
            String,
            String,
            String,
            Option<String>,
            Option<i64>,
            Option<i64>,
            String,
            String,
            Option<String>,
        );
        let epg_fut = async {
            let mut epg_by_norm: HashMap<String, Vec<EpgFact>> = HashMap::new();
            for key_chunk in unique_epg_keys.chunks(400) {
                let mut epg_qb = sqlx::QueryBuilder::<Sqlite>::new(
                    "SELECT channel_name, provider_id, normalized_title, sub_title, \
                     season_number, episode_number, uk_air_date, uk_air_time, description \
                     FROM epg_programmes WHERE uk_air_date >= ",
                );
                epg_qb.push_bind(epg_min_date);
                epg_qb.push(" AND normalized_title IN (");
                {
                    let mut separated = epg_qb.separated(", ");
                    for key in key_chunk {
                        separated.push_bind(key);
                    }
                }
                epg_qb.push(")");

                let rows: Vec<EpgCacheRow> = epg_qb
                    .build_query_as()
                    .fetch_all(pool)
                    .await
                    .unwrap_or_default();

                for (
                    channel_name,
                    provider_id,
                    normalized_title,
                    sub_title,
                    season_number,
                    episode_number,
                    uk_air_date,
                    uk_air_time,
                    description,
                ) in rows
                {
                    let is_enabled =
                        matches_sky_linear_subscription(&provider_id, enabled_subscriptions);
                    epg_by_norm
                        .entry(normalized_title)
                        .or_default()
                        .push(EpgFact {
                            channel_name,
                            provider_id,
                            season_number: season_number.and_then(|n| u32::try_from(n).ok()),
                            episode_number: episode_number.and_then(|n| u32::try_from(n).ok()),
                            sub_title,
                            description,
                            uk_air_date,
                            uk_air_time,
                            is_enabled,
                        });
                }
            }
            Ok::<HashMap<String, Vec<EpgFact>>, EngineError>(epg_by_norm)
        };

        let prov_fut = async {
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

            prov_qb
                .build_query_as::<(String, String)>()
                .fetch_all(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))
        };

        let season_prov_fut = async {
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

            season_prov_qb
                .build_query_as::<(String, i64, String)>()
                .fetch_all(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))
        };

        let watched_fut = async {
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

            watched_qb
                .build_query_as::<(String, i64, i64)>()
                .fetch_all(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))
        };

        type EpisodeMetaRow = (String, i64, i64, String, Option<String>);
        let ep_fut = async {
            let mut ep_qb = sqlx::QueryBuilder::<Sqlite>::new(
                "SELECT show_id, season_number, episode_number, name, air_date FROM episodes \
                 WHERE season_number > 0 AND show_id IN (",
            );
            {
                let mut separated = ep_qb.separated(", ");
                for id in ids {
                    separated.push_bind(id);
                }
            }
            ep_qb.push(") ORDER BY show_id ASC, season_number ASC, episode_number ASC");

            ep_qb
                .build_query_as::<EpisodeMetaRow>()
                .fetch_all(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))
        };

        let sched_fut = async {
            let mut sched_qb = sqlx::QueryBuilder::<Sqlite>::new(
                "SELECT show_id, show_title, season_number, episode_number, episode_title, \
                 air_date, air_time, provider_id, network_name \
                 FROM schedule_items WHERE season_number > 0 AND episode_number > 0 AND (show_id IN (",
            );
            {
                let mut separated = sched_qb.separated(", ");
                for id in ids {
                    separated.push_bind(id);
                }
            }
            sched_qb.push(")");
            if !title_keys.is_empty() {
                sched_qb.push(" OR (show_id IS NULL AND LOWER(TRIM(show_title)) IN (");
                let mut separated = sched_qb.separated(", ");
                for t in &title_keys {
                    separated.push_bind(t);
                }
                sched_qb.push("))");
            }
            sched_qb.push(") ORDER BY air_date ASC, air_time ASC");

            sched_qb
                .build_query_as::<ScheduleQueryRow>()
                .fetch_all(pool)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))
        };

        type MotnRow = (
            Option<String>,
            String,
            i64,
            i64,
            String,
            String,
            String,
            String,
        );
        let motn_fut = async {
            let mut motn_qb = sqlx::QueryBuilder::<Sqlite>::new(
                "SELECT show_id, show_title, season_number, episode_number, episode_title, \
                 air_date, provider_id, service_name \
                 FROM streaming_upcoming_drops WHERE season_number > 0 AND episode_number > 0 AND (show_id IN (",
            );
            {
                let mut separated = motn_qb.separated(", ");
                for id in ids {
                    separated.push_bind(id);
                }
            }
            motn_qb.push(")");
            if !title_keys.is_empty() {
                motn_qb.push(" OR (show_id IS NULL AND LOWER(TRIM(show_title)) IN (");
                let mut separated = motn_qb.separated(", ");
                for t in &title_keys {
                    separated.push_bind(t);
                }
                motn_qb.push("))");
            }
            motn_qb.push(") ORDER BY air_date ASC");

            let rows: Vec<MotnRow> = motn_qb
                .build_query_as()
                .fetch_all(pool)
                .await
                .unwrap_or_default();
            Ok::<Vec<MotnRow>, EngineError>(rows)
        };

        let (
            epg_by_norm,
            prov_rows,
            season_prov_rows,
            watched_rows,
            episode_rows,
            sched_rows,
            motn_rows,
        ) = tokio::try_join!(
            epg_fut,
            prov_fut,
            season_prov_fut,
            watched_fut,
            ep_fut,
            sched_fut,
            motn_fut,
        )?;

        if !epg_by_norm.is_empty() {
            for (show_id, keys) in show_epg_keys {
                let mut matched: Vec<EpgFact> = Vec::new();
                for key in &keys {
                    if let Some(facts) = epg_by_norm.get(key) {
                        matched.extend(facts.iter().cloned());
                    }
                }
                if !matched.is_empty() {
                    if let Some(entry) = inputs.get_mut(&show_id) {
                        entry.uk_epg = matched;
                    }
                }
            }
        }

        for (show_id, provider_id) in prov_rows {
            if let Some(entry) = inputs.get_mut(&show_id) {
                if !entry.gb_providers.contains(&provider_id) {
                    entry.gb_providers.push(provider_id);
                }
            }
        }

        for (show_id, season_num, provider_ids_json) in season_prov_rows {
            if let Ok(sn) = u32::try_from(season_num) {
                if let Ok(pids) = serde_json::from_str::<Vec<String>>(&provider_ids_json) {
                    if let Some(entry) = inputs.get_mut(&show_id) {
                        entry.season_gb_providers.insert(sn, pids);
                    }
                }
            }
        }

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

        for (show_id, s, e, name, air_date) in episode_rows {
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
                    overview: None,
                    watched,
                });
            }
        }

        // 4b. Only fetch episode overviews for the small subset of shows with unnumbered UK EPG hits
        let unnumbered_epg_show_ids: Vec<String> = inputs
            .iter()
            .filter_map(|(sid, entry)| {
                let has_unnumbered = entry
                    .uk_epg
                    .iter()
                    .any(|e| e.season_number.is_none() && e.episode_number.is_none());
                if has_unnumbered {
                    Some(sid.clone())
                } else {
                    None
                }
            })
            .collect();

        if !unnumbered_epg_show_ids.is_empty() {
            let mut ov_qb = sqlx::QueryBuilder::<Sqlite>::new(
                "SELECT show_id, season_number, episode_number, overview FROM episodes \
                 WHERE season_number > 0 AND overview IS NOT NULL AND TRIM(overview) != '' \
                 AND show_id IN (",
            );
            {
                let mut separated = ov_qb.separated(", ");
                for id in &unnumbered_epg_show_ids {
                    separated.push_bind(id);
                }
            }
            ov_qb.push(")");

            let ov_rows: Vec<(String, i64, i64, String)> = ov_qb
                .build_query_as()
                .fetch_all(pool)
                .await
                .unwrap_or_default();

            let mut ov_map: HashMap<String, HashMap<(u32, u32), String>> = HashMap::new();
            for (sid, s, e, ov) in ov_rows {
                if s > 0 && e >= 0 {
                    ov_map
                        .entry(sid)
                        .or_default()
                        .insert((s as u32, e as u32), ov);
                }
            }
            for (sid, ep_ov) in ov_map {
                if let Some(entry) = inputs.get_mut(&sid) {
                    for ep in &mut entry.episodes {
                        if let Some(ov) = ep_ov.get(&(ep.season_number, ep.episode_number)) {
                            ep.overview = Some(ov.clone());
                        }
                    }
                }
            }
        }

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
            if season_number <= 0 || episode_number <= 0 {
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
            } else {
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

        for (
            row_show_id,
            row_show_title,
            season_number,
            episode_number,
            episode_title,
            air_date,
            provider_id,
            service_name,
        ) in motn_rows
        {
            if season_number <= 0 || episode_number <= 0 {
                continue;
            }
            let s_u32 = season_number as u32;
            let e_u32 = episode_number as u32;
            let is_enabled = matches_sky_or_now_subscription(&provider_id, enabled_subscriptions);
            let (resolved_provider_id, resolved_network_name) = if provider_id == "now_tv"
                && !matches_subscription("now_tv", enabled_subscriptions)
                && matches_subscription("sky_tv", enabled_subscriptions)
            {
                ("sky_tv".to_string(), Some("NOW / Sky".to_string()))
            } else {
                (provider_id, Some(service_name))
            };

            let mut target_ids: Vec<String> = Vec::new();
            if let Some(ref sid) = row_show_id {
                if chunk_id_set.contains(sid.as_str()) {
                    target_ids.push(sid.clone());
                }
            } else {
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
                air_time: None,
                provider_id: resolved_provider_id,
                network_name: resolved_network_name,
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
