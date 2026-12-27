use shared::models::{EngineError, RawScheduleDrop, UpcomingDropCard};
use sqlx::{Pool, Sqlite};
use std::collections::HashSet;

use crate::pure::regional_air_date::{
    evaluate_regional_air_date, is_abc_disney_plus_uk_candidate, RegionalAirDateValidator,
};

pub(crate) type ScheduleDropRow = (
    String,
    Option<String>,
    String,
    String,
    i64,
    i64,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    i64,
    Option<String>,
    Option<String>,
);

pub(crate) fn map_schedule_drop_row(row: ScheduleDropRow) -> Option<RawScheduleDrop> {
    let (
        id,
        show_id,
        show_title,
        episode_title,
        season_number,
        episode_number,
        air_date,
        air_time,
        provider_id,
        provider_name,
        network_name,
        poster_url,
        is_free_to_air,
        origin_country,
        original_network,
    ) = row;

    let _status =
        evaluate_regional_air_date(origin_country.as_deref(), original_network.as_deref(), true);

    if !RegionalAirDateValidator::is_included_in_drops(
        origin_country.as_deref(),
        original_network.as_deref(),
        true,
    ) {
        return None;
    }

    Some(RawScheduleDrop {
        id,
        show_id,
        show_title,
        episode_title,
        season_number: season_number as u32,
        episode_number: episode_number as u32,
        air_date,
        air_time: if air_time.trim().is_empty() {
            None
        } else {
            Some(air_time)
        },
        provider_id,
        provider_name,
        network_name,
        poster_url,
        is_free_to_air: is_free_to_air == 1,
    })
}

pub(crate) type CandidateEpisodeRow = (
    i64,
    String,
    String,
    String,
    i64,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);

pub(crate) fn map_candidate_episode_row(
    row: CandidateEpisodeRow,
    enabled_providers: &HashSet<String>,
) -> Option<RawScheduleDrop> {
    let (
        id,
        show_id,
        show_title,
        episode_title,
        season_number,
        episode_number,
        air_date,
        origin_country,
        original_network,
        provider_ids_json,
        poster_url,
        has_uk_schedule,
    ) = row;

    let has_schedule = has_uk_schedule == 1;

    let provider_ids: Vec<String> = provider_ids_json
        .as_deref()
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();

    let abc_disney_verified = is_abc_disney_plus_uk_candidate(
        original_network.as_deref(),
        &provider_ids,
        enabled_providers,
    );

    let _status = evaluate_regional_air_date(
        origin_country.as_deref(),
        original_network.as_deref(),
        has_schedule || abc_disney_verified,
    );

    if !RegionalAirDateValidator::is_included_in_drops(
        origin_country.as_deref(),
        original_network.as_deref(),
        has_schedule || abc_disney_verified,
    ) {
        return None;
    }

    if has_schedule {
        return None;
    }

    let matched_provider = if abc_disney_verified {
        provider_ids.into_iter().find(|p| {
            let clean = p.trim().to_ascii_lowercase().replace(['-', ' '], "_");
            (clean == "disney_plus_uk" || clean == "disney_plus")
                && shared::models::matches_subscription(p, enabled_providers)
        })
    } else {
        provider_ids
            .into_iter()
            .find(|p| shared::models::matches_subscription(p, enabled_providers))
    };

    let provider_id = matched_provider?;
    let provider_name = match provider_id.to_ascii_lowercase().as_str() {
        "bbc_iplayer" => "BBC iPlayer".to_string(),
        "itvx" => "ITVX".to_string(),
        "channel4" | "channel_4" => "Channel 4".to_string(),
        "channel5" | "channel_5" => "Channel 5".to_string(),
        "sky_tv" | "sky" => "Sky TV".to_string(),
        "netflix_uk" | "netflix" => "Netflix UK".to_string(),
        "disney_plus_uk" | "disney_plus" => "Disney+ UK".to_string(),
        "amazon_prime_uk" | "prime_video_uk" | "prime_video" => "Prime Video UK".to_string(),
        "apple_tv_plus" | "apple_tv" => "Apple TV+".to_string(),
        "now_tv" | "now" => "NOW".to_string(),
        "paramount_plus_uk" | "paramount_plus" => "Paramount+ UK".to_string(),
        _ => provider_id.replace(['_', '-'], " "),
    };

    Some(RawScheduleDrop {
        id: format!("ep-{}", id),
        show_id: Some(show_id),
        show_title,
        episode_title,
        season_number: season_number as u32,
        episode_number: episode_number as u32,
        air_date,
        air_time: None,
        provider_id,
        provider_name,
        network_name: original_network,
        poster_url,
        is_free_to_air: false,
    })
}

pub(crate) async fn cross_reference_watchlist(
    pool: &Pool<Sqlite>,
    cards: &mut [UpcomingDropCard],
) -> Result<(), EngineError> {
    let watchlist_rows: Vec<(String, Option<String>)> = sqlx::query_as(
        r#"
        SELECT w.show_id, s.title
        FROM watchlist w
        LEFT JOIN shows s ON w.show_id = s.id
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|e| EngineError::DatabaseError(e.to_string()))?;

    let watchlist_ids: HashSet<String> = watchlist_rows.iter().map(|(id, _)| id.clone()).collect();
    let watchlist_titles: HashSet<String> = watchlist_rows
        .iter()
        .filter_map(|(_, title)| title.as_ref())
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    for card in cards {
        let matches_id = card
            .show_id
            .as_ref()
            .is_some_and(|id| watchlist_ids.contains(id));
        let matches_title = watchlist_titles.contains(&card.show_title.trim().to_lowercase());

        if matches_id || matches_title {
            card.mark_watchlist_priority();
        }
    }

    Ok(())
}
