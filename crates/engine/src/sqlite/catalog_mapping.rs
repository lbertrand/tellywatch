use crate::traits::PosterStatus;
use shared::models::ShowSearchResult;

const POSTER_STATUS_REMOTE: i64 = PosterStatus::Remote.as_db_value();
const POSTER_STATUS_CACHED: i64 = PosterStatus::Cached.as_db_value();
const POSTER_STATUS_NONE: i64 = PosterStatus::Unavailable.as_db_value();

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
        } else if poster_status.unwrap_or(POSTER_STATUS_REMOTE) == POSTER_STATUS_CACHED {
            Some(format!("/api/v1/images/posters/{id}.jpg"))
        } else {
            Some(trimmed.to_string())
        }
    } else if poster_status.unwrap_or(POSTER_STATUS_REMOTE) == POSTER_STATUS_CACHED {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_map_show_tuple_variations() {
        let row1 = (
            "1".into(),
            "Title".into(),
            Some(2020),
            None,
            Some("url".into()),
            "[]".into(),
            None,
            Some(POSTER_STATUS_NONE),
            None,
            None,
        );
        let res1 = map_show_tuple(row1);
        assert_eq!(res1.poster_url, None);

        let row2 = (
            "2".into(),
            "Title".into(),
            None,
            None,
            Some("  none  ".into()),
            "[]".into(),
            None,
            None,
            None,
            None,
        );
        let res2 = map_show_tuple(row2);
        assert_eq!(res2.poster_url, None);

        let row3 = (
            "3".into(),
            "Title".into(),
            None,
            None,
            Some("/custom/path.jpg".into()),
            "[]".into(),
            None,
            None,
            None,
            None,
        );
        let res3 = map_show_tuple(row3);
        assert_eq!(res3.poster_url, Some("/custom/path.jpg".into()));

        let row4 = (
            "4".into(),
            "Title".into(),
            None,
            None,
            Some("http://example.com/p.jpg".into()),
            "[]".into(),
            None,
            Some(POSTER_STATUS_CACHED),
            None,
            None,
        );
        let res4 = map_show_tuple(row4);
        assert_eq!(res4.poster_url, Some("/api/v1/images/posters/4.jpg".into()));

        let row5 = (
            "5".into(),
            "Title".into(),
            None,
            None,
            None,
            "[]".into(),
            None,
            Some(POSTER_STATUS_CACHED),
            None,
            None,
        );
        let res5 = map_show_tuple(row5);
        assert_eq!(res5.poster_url, Some("/api/v1/images/posters/5.jpg".into()));

        let row6 = (
            "6".into(),
            "Title".into(),
            None,
            None,
            None,
            "invalid json".into(),
            None,
            None,
            None,
            None,
        );
        let res6 = map_show_tuple(row6);
        assert!(res6.provider_ids.is_empty());
    }
}
