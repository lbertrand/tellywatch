use shared::models::ShowSearchResult;

/// `poster_status` value meaning no poster exists (0 = remote URL, 1 = locally cached).
const POSTER_STATUS_NONE: i64 = 2;

pub(crate) type ShowRowTuple = (
    String,
    String,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
    Option<f64>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

pub(crate) fn map_show_tuple(row: ShowRowTuple) -> ShowSearchResult {
    let (
        id,
        title,
        release_year,
        overview,
        poster_url,
        provider_ids_json,
        popularity,
        poster_status,
        imdb_id,
        tvdb_id,
    ) = row;
    let provider_ids: Vec<String> = serde_json::from_str(&provider_ids_json).unwrap_or_default();
    let resolved_poster = if poster_status == Some(POSTER_STATUS_NONE) {
        None
    } else if let Some(ref url) = poster_url {
        let trimmed = url.trim();
        if trimmed.is_empty() || trimmed == "none" {
            None
        } else if trimmed.starts_with('/') {
            Some(trimmed.to_string())
        } else if poster_status.unwrap_or(0) == 1 {
            Some(format!("/api/v1/images/posters/{id}.jpg"))
        } else {
            Some(trimmed.to_string())
        }
    } else if poster_status.unwrap_or(0) == 1 {
        Some(format!("/api/v1/images/posters/{id}.jpg"))
    } else {
        None
    };

    ShowSearchResult {
        id,
        title,
        release_year: release_year.map(|y| y as u32),
        overview,
        poster_url: resolved_poster,
        provider_ids,
        popularity,
        imdb_id,
        tvdb_id,
    }
}
