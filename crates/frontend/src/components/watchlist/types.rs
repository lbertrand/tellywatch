//! Domain models, filter modes, and pure sorting/filtering algorithms for Watchlist.

use shared::models::WatchlistEntry;

/// Filter mode for watchlist entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum WatchlistFilterMode {
    #[default]
    All,
    InProgress,
    Unstarted,
    Completed,
}

impl WatchlistFilterMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::All => "all",
            Self::InProgress => "in-progress",
            Self::Unstarted => "unstarted",
            Self::Completed => "completed",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::InProgress => "In Progress",
            Self::Unstarted => "Unstarted",
            Self::Completed => "Completed",
        }
    }
}

/// Sort order for watchlist entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum WatchlistSortOrder {
    #[default]
    InProgressFirst,
    NextAirDate,
    ProgressPercentage,
    Title,
}

impl WatchlistSortOrder {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InProgressFirst => "in-progress",
            Self::NextAirDate => "next-air-date",
            Self::ProgressPercentage => "progress",
            Self::Title => "title",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::InProgressFirst => "In-Progress First",
            Self::NextAirDate => "Next Air Date",
            Self::ProgressPercentage => "Progress",
            Self::Title => "Title (A-Z)",
        }
    }
}

/// Sorts watchlist entries placing in-progress titles first, then by title.
pub fn sort_watchlist_entries(entries: &mut [WatchlistEntry]) {
    entries.sort_by(|a, b| {
        let a_in_progress = a.progress.watched_episodes > 0 && !a.progress.is_completed;
        let b_in_progress = b.progress.watched_episodes > 0 && !b.progress.is_completed;
        match (a_in_progress, b_in_progress) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
        }
    });
}

/// Filters and sorts watchlist entries in memory according to query, filter pill, and sort selection.
pub fn filter_and_sort_watchlist_entries(
    entries: &[WatchlistEntry],
    query: &str,
    filter: WatchlistFilterMode,
    sort: WatchlistSortOrder,
) -> Vec<WatchlistEntry> {
    let normalized_query = query.trim().to_lowercase();
    let mut filtered: Vec<WatchlistEntry> = entries
        .iter()
        .filter(|entry| {
            let matches_query = normalized_query.is_empty()
                || entry.title.to_lowercase().contains(&normalized_query);
            if !matches_query {
                return false;
            }
            match filter {
                WatchlistFilterMode::All => true,
                WatchlistFilterMode::InProgress => {
                    entry.progress.watched_episodes > 0 && !entry.progress.is_completed
                }
                WatchlistFilterMode::Unstarted => entry.progress.watched_episodes == 0,
                WatchlistFilterMode::Completed => entry.progress.is_completed,
            }
        })
        .cloned()
        .collect();

    match sort {
        WatchlistSortOrder::InProgressFirst => {
            sort_watchlist_entries(&mut filtered);
        }
        WatchlistSortOrder::NextAirDate => {
            filtered.sort_by(|a, b| {
                let air_date_a_opt = a
                    .progress
                    .up_next
                    .as_ref()
                    .and_then(|up_next_episode| up_next_episode.air_date.as_deref());
                let air_date_b_opt = b
                    .progress
                    .up_next
                    .as_ref()
                    .and_then(|up_next_episode| up_next_episode.air_date.as_deref());
                match (air_date_a_opt, air_date_b_opt) {
                    (Some(air_date_a), Some(air_date_b)) => air_date_a
                        .cmp(air_date_b)
                        .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                }
            });
        }
        WatchlistSortOrder::ProgressPercentage => {
            filtered.sort_by(|a, b| {
                b.progress
                    .percentage
                    .partial_cmp(&a.progress.percentage)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            });
        }
        WatchlistSortOrder::Title => {
            filtered.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        }
    }

    filtered
}
