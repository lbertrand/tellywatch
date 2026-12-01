use shared::models::{EngineError, NextEpisodeAirInfo, RichShowDetail};
use sqlx::SqliteConnection;

#[derive(sqlx::FromRow)]
pub(crate) struct ShowDetailRow {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) original_title: Option<String>,
    pub(crate) origin_country: Option<String>,
    pub(crate) original_network: Option<String>,
    pub(crate) release_year: Option<i64>,
    pub(crate) overview: Option<String>,
    pub(crate) poster_url: Option<String>,
    pub(crate) provider_ids: String,
    pub(crate) popularity: Option<f64>,
    pub(crate) imdb_id: Option<String>,
    pub(crate) tvdb_id: Option<String>,
    pub(crate) backdrop_url: Option<String>,
    pub(crate) tagline: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) bbfc_rating: Option<String>,
    pub(crate) genres: Option<String>,
    pub(crate) episode_run_time: Option<i64>,
    pub(crate) vote_average: Option<f64>,
    pub(crate) next_episode_to_air: Option<String>,
    pub(crate) next_episode_season: Option<i64>,
    pub(crate) next_episode_number: Option<i64>,
    pub(crate) next_episode_name: Option<String>,
    pub(crate) next_episode_air_date: Option<String>,
}

pub(crate) fn parse_next_episode(
    json_col: Option<String>,
    season: Option<i64>,
    number: Option<i64>,
    name: Option<String>,
    air_date: Option<String>,
) -> Option<NextEpisodeAirInfo> {
    if let Some(raw) = json_col {
        if let Ok(parsed) = serde_json::from_str::<NextEpisodeAirInfo>(&raw) {
            return Some(parsed);
        }
    }
    let (s, e, date) = (season?, number?, air_date?);
    Some(NextEpisodeAirInfo {
        season_number: s as u32,
        episode_number: e as u32,
        name: name.unwrap_or_else(|| format!("Episode {e}")),
        air_date: date,
        air_time: None,
        network_name: None,
    })
}

pub(crate) async fn upsert_show_videos_and_providers(
    conn: &mut SqliteConnection,
    detail: &RichShowDetail,
) -> Result<(), EngineError> {
    sqlx::query("DELETE FROM show_videos WHERE show_id = ?")
        .bind(&detail.id)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    if let Some(ref trailer) = detail.trailer {
        sqlx::query(
            "INSERT INTO show_videos (show_id, key, site, name, video_type, official) VALUES (?, ?, ?, ?, 'Trailer', ?)",
        )
        .bind(&detail.id)
        .bind(&trailer.key)
        .bind(&trailer.site)
        .bind(&trailer.name)
        .bind(i64::from(trailer.official))
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
    }

    sqlx::query("DELETE FROM show_providers WHERE show_id = ?")
        .bind(&detail.id)
        .execute(&mut *conn)
        .await
        .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    if !detail.provider_links.is_empty() {
        for chunk in detail.provider_links.chunks(200) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT INTO show_providers (show_id, provider_id, provider_name, icon_slug, url, region) ",
            );
            qb.push_values(chunk, |mut b, link| {
                b.push_bind(&detail.id)
                    .push_bind(&link.provider_id)
                    .push_bind(&link.provider_name)
                    .push_bind(&link.icon_slug)
                    .push_bind(&link.url)
                    .push("'GB'");
            });
            qb.push(
                " ON CONFLICT(show_id, provider_id) DO UPDATE SET \
                  provider_name = excluded.provider_name, \
                  icon_slug = excluded.icon_slug, \
                  url = excluded.url",
            );
            qb.build()
                .execute(&mut *conn)
                .await
                .map_err(|e| EngineError::DatabaseError(e.to_string()))?;
        }
    }

    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let fetched_at = crate::pure::daily_export::format_rfc3339(now_secs);
    let ids_json = serde_json::to_string(&detail.provider_ids).unwrap_or_else(|_| "[]".into());
    let names: Vec<&str> = detail
        .provider_links
        .iter()
        .map(|l| l.provider_name.as_str())
        .collect();
    let names_json = serde_json::to_string(&names).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO show_watch_provider_cache (show_id, season_number, region, provider_ids, raw_provider_names, fetched_at) \
         VALUES (?, -1, 'GB', ?, ?, ?) \
         ON CONFLICT(show_id, season_number, region) DO UPDATE SET \
           provider_ids = excluded.provider_ids, \
           raw_provider_names = excluded.raw_provider_names, \
           fetched_at = excluded.fetched_at",
    )
    .bind(&detail.id)
    .bind(ids_json)
    .bind(names_json)
    .bind(fetched_at)
    .execute(&mut *conn)
    .await
    .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    Ok(())
}
