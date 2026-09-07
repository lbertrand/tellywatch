use shared::models::ScheduleItem;

/// Pure deduplication and merging engine for UK broadcast and streaming schedule items.
pub struct ScheduleMerger;

impl ScheduleMerger {
    /// Merges TVMaze and TMDB schedule items, deduplicating records by ID or show title.
    /// When duplicates exist across sources, TVMaze broadcast timing and provider metadata
    /// are retained, while higher-fidelity TMDB poster art is prioritized.
    pub fn merge(tvmaze: Vec<ScheduleItem>, tmdb: Vec<ScheduleItem>) -> Vec<ScheduleItem> {
        let mut result = Vec::with_capacity(tvmaze.len() + tmdb.len());
        let mut matched_tmdb_indices = vec![false; tmdb.len()];

        for mut tv_item in tvmaze {
            // Check for matching TMDB record
            let mut matched_idx = None;
            for (idx, tmdb_item) in tmdb.iter().enumerate() {
                if !matched_tmdb_indices[idx] && is_duplicate(&tv_item, tmdb_item) {
                    matched_idx = Some(idx);
                    break;
                }
            }

            if let Some(idx) = matched_idx {
                matched_tmdb_indices[idx] = true;
                let tmdb_item = &tmdb[idx];

                // Retain TMDB poster art when available
                if tmdb_item.poster_url.is_some() {
                    tv_item.poster_url = tmdb_item.poster_url.clone();
                }

                // Fallback deep link if TVMaze does not provide one
                if tv_item.deep_link.is_none() && tmdb_item.deep_link.is_some() {
                    tv_item.deep_link = tmdb_item.deep_link.clone();
                }

                // Exact broadcast time (tv_item.air_time) is explicitly preserved
            }

            result.push(tv_item);
        }

        // Append any unmatched TMDB records
        for (idx, tmdb_item) in tmdb.into_iter().enumerate() {
            if !matched_tmdb_indices[idx] {
                result.push(tmdb_item);
            }
        }

        result
    }
}

/// Convenience standalone function wrapping `ScheduleMerger::merge`.
pub fn merge_schedules(tvmaze: Vec<ScheduleItem>, tmdb: Vec<ScheduleItem>) -> Vec<ScheduleItem> {
    ScheduleMerger::merge(tvmaze, tmdb)
}

/// Normalizes a show title by trimming whitespace and converting to lowercase.
pub fn normalize_title(title: &str) -> String {
    title.trim().to_lowercase()
}

/// Determines whether two schedule items represent the same show.
pub fn is_duplicate(a: &ScheduleItem, b: &ScheduleItem) -> bool {
    if a.id == b.id {
        return true;
    }
    let norm_a = normalize_title(&a.show_title);
    let norm_b = normalize_title(&b.show_title);
    !norm_a.is_empty() && norm_a == norm_b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_item(id: &str, title: &str, time: &str, poster: Option<&str>) -> ScheduleItem {
        ScheduleItem {
            id: id.to_string(),
            show_title: title.to_string(),
            episode_title: "Episode 1".to_string(),
            season_number: 1,
            episode_number: 1,
            air_date: "2024-05-11".to_string(),
            air_time: time.to_string(),
            provider_id: "bbc_iplayer".to_string(),
            provider_name: "BBC iPlayer".to_string(),
            is_free_to_air: true,
            deep_link: None,
            poster_url: poster.map(|p| p.to_string()),
        }
    }

    #[test]
    fn test_merge_duplicate_retains_tmdb_poster_and_tvmaze_time() {
        let mut tvmaze_item = dummy_item(
            "tvmaze_1",
            "Doctor Who",
            "20:00",
            Some("https://static.tvmaze.com/doctor_who_low.jpg"),
        );
        tvmaze_item.deep_link = Some("https://www.bbc.co.uk/iplayer/doctor_who".into());

        let mut tmdb_item = dummy_item(
            "tmdb_94997",
            "Doctor Who",
            "00:00",
            Some("https://image.tmdb.org/t/p/w500/doctor_who_high.jpg"),
        );
        tmdb_item.provider_id = "disney_plus_uk".into();
        tmdb_item.deep_link = Some("https://www.themoviedb.org/tv/94997".into());

        let merged = ScheduleMerger::merge(vec![tvmaze_item], vec![tmdb_item]);
        assert_eq!(merged.len(), 1, "Expected 1 merged deduplicated item");
        assert_eq!(merged[0].id, "tvmaze_1");
        assert_eq!(merged[0].show_title, "Doctor Who");
        assert_eq!(
            merged[0].air_time, "20:00",
            "Must retain TVMaze exact broadcast time"
        );
        assert_eq!(
            merged[0].poster_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/doctor_who_high.jpg"),
            "Must retain TMDB high-res poster"
        );
        assert_eq!(
            merged[0].deep_link.as_deref(),
            Some("https://www.bbc.co.uk/iplayer/doctor_who"),
            "Must preserve TVMaze deep link when already present"
        );
    }

    #[test]
    fn test_merge_unique_shows_both_retained_unmodified() {
        let tvmaze = vec![dummy_item("tv_1", "Sherlock", "21:00", None)];
        let tmdb = vec![dummy_item("tmdb_2", "Slow Horses", "00:00", None)];

        let merged = merge_schedules(tvmaze, tmdb);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].show_title, "Sherlock");
        assert_eq!(merged[0].air_time, "21:00");
        assert_eq!(merged[1].show_title, "Slow Horses");
        assert_eq!(merged[1].air_time, "00:00");
    }

    #[test]
    fn test_merge_duplicate_by_exact_id() {
        let tv = vec![dummy_item("shared_id", "Title A", "18:00", None)];
        let tmdb = vec![dummy_item(
            "shared_id",
            "Title B",
            "00:00",
            Some("https://image.tmdb.org/poster.jpg"),
        )];

        let merged = ScheduleMerger::merge(tv, tmdb);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, "shared_id");
        assert_eq!(merged[0].show_title, "Title A");
        assert_eq!(merged[0].air_time, "18:00");
        assert_eq!(
            merged[0].poster_url.as_deref(),
            Some("https://image.tmdb.org/poster.jpg")
        );
    }

    #[test]
    fn test_merge_duplicate_case_insensitive_and_whitespace() {
        let tv = vec![dummy_item("tv_1", "  Doctor Who  ", "20:00", None)];
        let tmdb = vec![dummy_item(
            "tmdb_1",
            "doctor who",
            "00:00",
            Some("https://image.tmdb.org/poster.jpg"),
        )];

        let merged = ScheduleMerger::merge(tv, tmdb);
        assert_eq!(merged.len(), 1);
        assert_eq!(
            merged[0].poster_url.as_deref(),
            Some("https://image.tmdb.org/poster.jpg")
        );
    }

    #[test]
    fn test_merge_tmdb_poster_none_retains_tvmaze_poster() {
        let tv = vec![dummy_item(
            "tv_1",
            "Doctor Who",
            "20:00",
            Some("https://tvmaze.jpg"),
        )];
        let tmdb = vec![dummy_item("tmdb_1", "Doctor Who", "00:00", None)];

        let merged = ScheduleMerger::merge(tv, tmdb);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].poster_url.as_deref(), Some("https://tvmaze.jpg"));
    }

    #[test]
    fn test_merge_both_posters_none() {
        let tv = vec![dummy_item("tv_1", "Doctor Who", "20:00", None)];
        let tmdb = vec![dummy_item("tmdb_1", "Doctor Who", "00:00", None)];

        let merged = ScheduleMerger::merge(tv, tmdb);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].poster_url, None);
    }

    #[test]
    fn test_merge_deep_link_fallback_when_tvmaze_none() {
        let tv = vec![dummy_item("tv_1", "Doctor Who", "20:00", None)];
        let mut tmdb_item = dummy_item("tmdb_1", "Doctor Who", "00:00", None);
        tmdb_item.deep_link = Some("https://themoviedb.org/tv/123".into());

        let merged = ScheduleMerger::merge(tv, vec![tmdb_item]);
        assert_eq!(merged.len(), 1);
        assert_eq!(
            merged[0].deep_link.as_deref(),
            Some("https://themoviedb.org/tv/123")
        );
    }

    #[test]
    fn test_merge_empty_inputs() {
        let merged = ScheduleMerger::merge(vec![], vec![]);
        assert!(merged.is_empty());

        let tv = vec![dummy_item("tv_1", "Doctor Who", "20:00", None)];
        let merged_tv_only = ScheduleMerger::merge(tv.clone(), vec![]);
        assert_eq!(merged_tv_only.len(), 1);

        let tmdb = vec![dummy_item("tmdb_1", "Slow Horses", "00:00", None)];
        let merged_tmdb_only = ScheduleMerger::merge(vec![], tmdb.clone());
        assert_eq!(merged_tmdb_only.len(), 1);
    }

    #[test]
    fn test_empty_titles_do_not_match_unless_ids_match() {
        let tv = vec![dummy_item("id_1", "   ", "20:00", None)];
        let tmdb = vec![dummy_item("id_2", "", "00:00", None)];

        let merged = ScheduleMerger::merge(tv, tmdb);
        assert_eq!(
            merged.len(),
            2,
            "Distinct empty titles must not match as duplicates"
        );
    }

    #[test]
    fn test_is_duplicate_logic() {
        let item_a = dummy_item("id_1", "Show A", "20:00", None);
        let item_b = dummy_item("id_2", "show a", "00:00", None);
        let item_c = dummy_item("id_3", "Show C", "20:00", None);
        let item_same_id = dummy_item("id_1", "Different", "20:00", None);

        assert!(is_duplicate(&item_a, &item_b));
        assert!(is_duplicate(&item_a, &item_same_id));
        assert!(!is_duplicate(&item_a, &item_c));
    }
}
