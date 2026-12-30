//! Domain models, filter modes, and pure sorting/filtering algorithms for Watchlist.

use shared::models::WatchlistEntry;

/// Helper to determine if a show is ended or canceled based on its status string.
pub fn is_show_ended(status: Option<&str>) -> bool {
    match status {
        Some(s) => {
            let lower = s.trim().to_lowercase();
            lower == "ended" || lower == "canceled" || lower == "cancelled"
        }
        None => false,
    }
}

/// Helper to determine if a show is ended/canceled AND fully watched.
/// Only completed ended shows are partitioned into the collapsible archive.
pub fn is_show_ended_and_completed(entry: &WatchlistEntry) -> bool {
    if let Some(ref avail) = entry.availability {
        return matches!(avail.category, shared::models::WatchCategory::Completed);
    }
    is_show_ended(entry.status.as_deref()) && entry.progress.is_completed
}

/// Helper to determine if an ongoing show is caught up with no confirmed UK drop scheduled yet.
/// These shows move out of the main active grid into the collapsible "Caught Up" bar until a
/// new confirmed release appears (moving them to `AvailableNow` or `AiringSoon`).
pub fn is_show_caught_up_awaiting_drop(entry: &WatchlistEntry) -> bool {
    if is_show_ended_and_completed(entry) {
        return false;
    }
    if let Some(ref avail) = entry.availability {
        return matches!(avail.category, shared::models::WatchCategory::CaughtUp)
            || (avail.is_caught_up
                && matches!(
                    avail.category,
                    shared::models::WatchCategory::AwaitingUkDate { .. }
                ));
    }
    !is_show_ended(entry.status.as_deref())
        && entry.progress.watched_episodes > 0
        && entry.progress.is_completed
        && entry.progress.up_next.is_none()
}

/// Priority rank for active watchlist entries:
/// 0: Ready in-progress (Netflix drops / released episodes in progress)
/// 1: Ready unstarted (episodes available now, unstarted)
/// 2: Airing soon (scheduled in the future, ordered soonest date first)
/// 3: Caught up / awaiting UK date (ongoing series, all aired episodes watched)
/// 4: Not on your services (carried only on unsubscribed UK providers)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActiveWatchlistPriority {
    ReadyInProgress = 0,
    ReadyUnstarted = 1,
    AiringSoon = 2,
    CaughtUp = 3,
    NotOnYourServices = 4,
}

/// Classifies an active entry into its priority tier and optional air date.
pub fn classify_active_entry(entry: &WatchlistEntry) -> (ActiveWatchlistPriority, Option<String>) {
    if let Some(ref avail) = entry.availability {
        return match avail.category {
            shared::models::WatchCategory::AvailableNow { in_progress: true } => {
                (ActiveWatchlistPriority::ReadyInProgress, None)
            }
            shared::models::WatchCategory::AvailableNow { in_progress: false } => {
                (ActiveWatchlistPriority::ReadyUnstarted, None)
            }
            shared::models::WatchCategory::AiringSoon { ref date } => {
                (ActiveWatchlistPriority::AiringSoon, Some(date.clone()))
            }
            shared::models::WatchCategory::AwaitingUkDate { .. }
            | shared::models::WatchCategory::CaughtUp
            | shared::models::WatchCategory::Completed => (ActiveWatchlistPriority::CaughtUp, None),
            shared::models::WatchCategory::NotOnYourServices { .. } => {
                (ActiveWatchlistPriority::NotOnYourServices, None)
            }
        };
    }

    if entry.progress.is_completed {
        return (ActiveWatchlistPriority::CaughtUp, None);
    }

    if let Some(ref up_next) = entry.progress.up_next {
        if let Some(ref air_date) = up_next.air_date {
            if crate::utils::date::is_strictly_future(air_date) {
                return (ActiveWatchlistPriority::AiringSoon, Some(air_date.clone()));
            }
        }
    }

    // Has unwatched episodes available now (or no future restriction)
    if entry.progress.watched_episodes > 0 {
        (ActiveWatchlistPriority::ReadyInProgress, None)
    } else if entry.progress.total_episodes == 0 && entry.progress.up_next.is_none() {
        (ActiveWatchlistPriority::CaughtUp, None)
    } else {
        (ActiveWatchlistPriority::ReadyUnstarted, None)
    }
}

/// Sorts active watchlist entries placing:
/// 1. Ready in-progress (Netflix drops / available now)
/// 2. Ready unstarted
/// 3. Airing soon (soonest air date first)
/// 4. Caught up
///
/// Ties broken by title (case-insensitive A–Z).
pub fn sort_active_watchlist_entries(entries: &mut [WatchlistEntry]) {
    entries.sort_by(|a, b| {
        let (prio_a, date_a) = classify_active_entry(a);
        let (prio_b, date_b) = classify_active_entry(b);
        if prio_a != prio_b {
            return prio_a.cmp(&prio_b);
        }
        if prio_a == ActiveWatchlistPriority::AiringSoon {
            match (&date_a, &date_b) {
                (Some(da), Some(db)) => {
                    let ord = da.cmp(db);
                    if ord != std::cmp::Ordering::Equal {
                        return ord;
                    }
                }
                (Some(_), None) => return std::cmp::Ordering::Less,
                (None, Some(_)) => return std::cmp::Ordering::Greater,
                (None, None) => {}
            }
        }
        let in_prog_a = a.progress.watched_episodes > 0;
        let in_prog_b = b.progress.watched_episodes > 0;
        if in_prog_a != in_prog_b {
            return in_prog_b.cmp(&in_prog_a);
        }
        a.title.to_lowercase().cmp(&b.title.to_lowercase())
    });
}

/// Splits watchlist entries into active shows (smart priority order),
/// caught-up ongoing shows without a confirmed UK drop (A–Z),
/// and ended-completed shows (A–Z alphabetical archive).
pub fn partition_watchlist_sections(
    mut entries: Vec<WatchlistEntry>,
) -> (
    Vec<WatchlistEntry>,
    Vec<WatchlistEntry>,
    Vec<WatchlistEntry>,
) {
    let mut active = Vec::new();
    let mut caught_up = Vec::new();
    let mut ended_completed = Vec::new();
    for entry in entries.drain(..) {
        if is_show_ended_and_completed(&entry) {
            ended_completed.push(entry);
        } else if is_show_caught_up_awaiting_drop(&entry) {
            caught_up.push(entry);
        } else {
            active.push(entry);
        }
    }
    sort_active_watchlist_entries(&mut active);
    caught_up.sort_by_key(|a| a.title.to_lowercase());
    ended_completed.sort_by_key(|a| a.title.to_lowercase());
    (active, caught_up, ended_completed)
}

/// Splits watchlist entries into active shows (smart priority order)
/// and ended-completed shows (A–Z alphabetical archive).
pub fn partition_watchlist_entries(
    mut entries: Vec<WatchlistEntry>,
) -> (Vec<WatchlistEntry>, Vec<WatchlistEntry>) {
    let mut active = Vec::new();
    let mut ended_completed = Vec::new();
    for entry in entries.drain(..) {
        if is_show_ended_and_completed(&entry) {
            ended_completed.push(entry);
        } else {
            active.push(entry);
        }
    }
    sort_active_watchlist_entries(&mut active);
    ended_completed.sort_by_key(|a| a.title.to_lowercase());
    (active, ended_completed)
}

/// Filter mode for watchlist entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum WatchlistFilterMode {
    #[default]
    All,
    Ongoing,
    Ended,
    InProgress,
    Unstarted,
    Completed,
}

impl WatchlistFilterMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Ongoing => "ongoing",
            Self::Ended => "ended",
            Self::InProgress => "in-progress",
            Self::Unstarted => "unstarted",
            Self::Completed => "completed",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Ongoing => "Ongoing",
            Self::Ended => "Ended",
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
            Self::InProgressFirst => "active-first",
            Self::NextAirDate => "airing-soonest",
            Self::ProgressPercentage => "most-watched",
            Self::Title => "a-z",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::InProgressFirst => "Active First",
            Self::NextAirDate => "Airing Soonest",
            Self::ProgressPercentage => "Most Watched",
            Self::Title => "A–Z",
        }
    }
}

/// Sorts watchlist entries placing active shows first in priority order,
/// then completed-ended titles in alphabetical order.
pub fn sort_watchlist_entries(entries: &mut [WatchlistEntry]) {
    entries.sort_by(|a, b| {
        let a_archived = is_show_ended_and_completed(a);
        let b_archived = is_show_ended_and_completed(b);
        match (a_archived, b_archived) {
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (true, true) => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            (false, false) => {
                let (prio_a, date_a) = classify_active_entry(a);
                let (prio_b, date_b) = classify_active_entry(b);
                if prio_a != prio_b {
                    return prio_a.cmp(&prio_b);
                }
                if prio_a == ActiveWatchlistPriority::AiringSoon {
                    match (&date_a, &date_b) {
                        (Some(da), Some(db)) => {
                            let ord = da.cmp(db);
                            if ord != std::cmp::Ordering::Equal {
                                return ord;
                            }
                        }
                        (Some(_), None) => return std::cmp::Ordering::Less,
                        (None, Some(_)) => return std::cmp::Ordering::Greater,
                        (None, None) => {}
                    }
                }
                a.title.to_lowercase().cmp(&b.title.to_lowercase())
            }
        }
    });
}

/// Filters watchlist entries by search query and filter mode without sorting.
pub fn filter_watchlist_entries(
    entries: &[WatchlistEntry],
    query: &str,
    filter: WatchlistFilterMode,
) -> Vec<WatchlistEntry> {
    let normalized_query = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| {
            let matches_query = normalized_query.is_empty()
                || entry.title.to_lowercase().contains(&normalized_query);
            if !matches_query {
                return false;
            }
            match filter {
                WatchlistFilterMode::All => true,
                WatchlistFilterMode::Ongoing => !is_show_ended(entry.status.as_deref()),
                WatchlistFilterMode::Ended => is_show_ended(entry.status.as_deref()),
                WatchlistFilterMode::InProgress => entry
                    .availability
                    .as_ref()
                    .map(|a| {
                        entry.progress.watched_episodes > 0
                            && !matches!(
                                a.category,
                                shared::models::WatchCategory::CaughtUp
                                    | shared::models::WatchCategory::Completed
                            )
                            && !a.is_caught_up
                    })
                    .unwrap_or_else(|| {
                        entry.progress.watched_episodes > 0 && !entry.progress.is_completed
                    }),
                WatchlistFilterMode::Unstarted => entry.progress.watched_episodes == 0,
                WatchlistFilterMode::Completed => entry
                    .availability
                    .as_ref()
                    .map(|a| {
                        a.is_caught_up
                            || matches!(
                                a.category,
                                shared::models::WatchCategory::CaughtUp
                                    | shared::models::WatchCategory::Completed
                            )
                    })
                    .unwrap_or_else(|| entry.progress.is_completed),
            }
        })
        .cloned()
        .collect()
}

/// Sorts a slice of watchlist entries according to the requested `WatchlistSortOrder`.
pub fn apply_watchlist_sort_order(entries: &mut [WatchlistEntry], sort: WatchlistSortOrder) {
    match sort {
        WatchlistSortOrder::InProgressFirst => {
            sort_watchlist_entries(entries);
        }
        WatchlistSortOrder::NextAirDate => {
            entries.sort_by(|a, b| {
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
            entries.sort_by(|a, b| {
                b.progress
                    .percentage
                    .partial_cmp(&a.progress.percentage)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            });
        }
        WatchlistSortOrder::Title => {
            entries.sort_by_key(|a| a.title.to_lowercase());
        }
    }
}

/// Filters and sorts watchlist entries in memory according to query, filter pill, and sort selection.
pub fn filter_and_sort_watchlist_entries(
    entries: &[WatchlistEntry],
    query: &str,
    filter: WatchlistFilterMode,
    sort: WatchlistSortOrder,
) -> Vec<WatchlistEntry> {
    let mut filtered = filter_watchlist_entries(entries, query, filter);
    apply_watchlist_sort_order(&mut filtered, sort);
    filtered
}
