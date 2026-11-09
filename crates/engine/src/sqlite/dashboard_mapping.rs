use shared::models::{EngineError, RawScheduleDrop, UpcomingDropCard};
use sqlx::{Pool, Sqlite};
use std::collections::HashSet;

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
);

pub(crate) fn map_schedule_drop_row(row: ScheduleDropRow) -> RawScheduleDrop {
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
    ) = row;

    RawScheduleDrop {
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
    }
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
